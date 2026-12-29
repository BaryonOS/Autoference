use super::open_cpu_ledger;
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
        let path = base.join(format!("autoference-ledger-{tag}-{}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        Self(path)
    }

    fn file(&self) -> PathBuf {
        self.0.join("cold-cpu.sqlite3")
    }

    fn refuse_without_changes(&self, original: &Path) {
        let bytes = fs::read(original).unwrap();
        let permissions = fs::metadata(original).unwrap().permissions();
        assert!(open_cpu_ledger(&self.0).is_err());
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
        VALUES ('trial','signature',1,'running','{}');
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
         WHERE r.id='trial' AND c.id='campaign' AND NOT EXISTS (SELECT 1 FROM experiments)",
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
    state.refuse_without_changes(&file);
}

#[test]
fn symlink_to_valid_ledger_is_not_followed_or_replaced() {
    let state = State::new("link");
    drop(open_cpu_ledger(&state.0).unwrap());
    let original = state.0.join("original");
    fs::rename(state.file(), &original).unwrap();
    symlink(&original, state.file()).unwrap();
    state.refuse_without_changes(&original);
    assert_eq!(fs::read_link(state.file()).unwrap(), original);
}

#[test]
fn public_ledger_and_public_directory_are_refused() {
    let state = State::new("permissions");
    drop(open_cpu_ledger(&state.0).unwrap());
    let file = state.file();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    state.refuse_without_changes(&file);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    fs::set_permissions(&state.0, fs::Permissions::from_mode(0o755)).unwrap();
    state.refuse_without_changes(&file);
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
    state.refuse_without_changes(&file);
    fs::remove_file(&file).unwrap();
    drop(open_cpu_ledger(&state.0).unwrap());
    let helper = state.0.join("cold-cpu.sqlite3-journal");
    fs::write(&helper, b"private").unwrap();
    fs::set_permissions(&helper, fs::Permissions::from_mode(0o644)).unwrap();
    state.refuse_without_changes(&file);
    assert_eq!(fs::read(&helper).unwrap(), b"private");
}
