use super::{open_cpu_ledger, StoreError};
use rusqlite::Connection;
use std::fs;
use std::os::unix::fs::{symlink, DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

struct State(PathBuf);

impl State {
    fn new(tag: &str) -> Self {
        let base = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|dir| dir.is_dir())
            .unwrap_or_else(|| {
                std::env::current_exe()
                    .unwrap()
                    .parent()
                    .unwrap()
                    .to_owned()
            });
        for suffix in 0..128 {
            let path = base.join(format!(
                "autoference-ledger-{tag}-{}-{suffix}",
                std::process::id()
            ));
            match fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("ledger test setup failed: {e}"),
            }
        }
        panic!("no unused ledger fixture name")
    }

    fn file(&self) -> PathBuf {
        self.0.join("cold-cpu.sqlite3")
    }

    fn refuse_without_changes(&self, original: &Path, expected: StoreError) {
        let bytes = fs::read(original).unwrap();
        let permissions = fs::metadata(original).unwrap().permissions();
        assert_eq!(open_cpu_ledger(&self.0).unwrap_err(), expected);
        assert_eq!(fs::read(original).unwrap(), bytes);
        assert_eq!(fs::metadata(original).unwrap().permissions(), permissions);
    }
}

impl Drop for State {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn private_ledger_reopens_with_campaign_and_run_intact() {
    let state = State::new("reopen");
    let db = open_cpu_ledger(&state.0).unwrap();
    assert_eq!(
        fs::metadata(state.file()).unwrap().permissions().mode() & 0o077,
        0
    );
    db.execute_batch(
        "INSERT INTO runs(id, signature, started, status, metadata)
        VALUES ('trial','signature',1,'interrupted','{}');
        INSERT INTO research_campaigns VALUES ('campaign','signature',1,'{}');
        INSERT INTO campaign_sessions VALUES ('trial','campaign','local');",
    )
    .unwrap();
    drop(db);
    let reopened = open_cpu_ledger(&state.0).unwrap();
    let count: i64 = reopened
        .query_row(
            "SELECT count(*) FROM runs r JOIN campaign_sessions s ON s.run_id=r.id
         JOIN research_campaigns c ON c.id=s.campaign_id
         WHERE r.id='trial' AND r.status='interrupted' AND c.id='campaign' AND NOT EXISTS (SELECT 1 FROM experiments)",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
}

#[test]
fn foreign_database_is_not_adopted() {
    let state = State::new("foreign");
    let file = state.file();
    let db = Connection::open(&file).unwrap();
    db.execute_batch("CREATE TABLE unrelated(data TEXT); INSERT INTO unrelated VALUES('keep'); PRAGMA user_version=1;").unwrap();
    drop(db);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    state.refuse_without_changes(&file, StoreError::WrongSchema);
}

#[test]
fn symlink_to_valid_ledger_is_not_followed_or_replaced() {
    let state = State::new("link");
    drop(open_cpu_ledger(&state.0).unwrap());
    let original = state.0.join("original");
    fs::rename(state.file(), &original).unwrap();
    symlink(&original, state.file()).unwrap();
    state.refuse_without_changes(&original, StoreError::Unavailable);
    assert_eq!(fs::read_link(state.file()).unwrap(), original);
}

#[test]
fn public_ledger_and_public_directory_are_refused() {
    let state = State::new("permissions");
    drop(open_cpu_ledger(&state.0).unwrap());
    let file = state.file();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    state.refuse_without_changes(&file, StoreError::Unavailable);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    fs::set_permissions(&state.0, fs::Permissions::from_mode(0o755)).unwrap();
    state.refuse_without_changes(&file, StoreError::Unavailable);
    assert_eq!(
        fs::metadata(&state.0).unwrap().permissions().mode() & 0o777,
        0o755
    );
}

#[test]
fn existing_empty_file_and_exposed_helpers_are_not_adopted() {
    let state = State::new("empty");
    let file = state.file();
    fs::write(&file, []).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    state.refuse_without_changes(&file, StoreError::WrongSchema);
    fs::remove_file(&file).unwrap();
    drop(open_cpu_ledger(&state.0).unwrap());
    let helper = state.0.join("cold-cpu.sqlite3-journal");
    fs::write(&helper, b"private").unwrap();
    fs::set_permissions(&helper, fs::Permissions::from_mode(0o644)).unwrap();
    state.refuse_without_changes(&file, StoreError::Unavailable);
    assert_eq!(fs::read(&helper).unwrap(), b"private");
}

#[test]
fn concurrent_creation_never_reinitializes_the_winning_ledger() {
    let state = State::new("concurrent");
    let ready = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let open = || {
            ready.wait();
            open_cpu_ledger(&state.0).map(|db| {
                db.execute(
                    "INSERT INTO runs(id) VALUES ('winner') ON CONFLICT DO NOTHING",
                    [],
                )
                .unwrap()
            })
        };
        let other = scope.spawn(open);
        let results = [open(), other.join().unwrap()];
        assert_eq!(results.iter().filter(|r| **r == Ok(1)).count(), 1);
    });
    let db = open_cpu_ledger(&state.0).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM runs WHERE id='winner'", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn an_open_ledger_for_a_replaced_directory_cannot_be_reconciled() {
    let state = State::new("held");
    let held = fs::File::open(&state.0).unwrap();
    let original = open_cpu_ledger(&state.0).unwrap();
    let name = "cold-cpu.sqlite3";
    crate::verify_held_database(&original, &held, name).unwrap();
    drop(original);
    let away = state.0.with_extension("away");
    fs::rename(&state.0, &away).unwrap();
    fs::DirBuilder::new().mode(0o700).create(&state.0).unwrap();
    let foreign = open_cpu_ledger(&state.0).unwrap();
    assert!(crate::verify_held_database(&foreign, &held, name).is_err());
    let other = State::new("other");
    fs::rename(state.0.join(name), other.0.join(name)).unwrap();
    fs::remove_dir(&state.0).unwrap();
    fs::rename(&away, &state.0).unwrap();
    assert!(crate::verify_held_database(&foreign, &held, name).is_err());
}
