//! R04 runtime trust store (ADR-009): one local decision per runtime
//! closure identity. No path, file name, host or user name is stored; the
//! decision date is kept per calendar day (UTC) only. A missing row means
//! `Unverified`. `Verified` cannot be stored: no checked signature path
//! exists yet, and a content hash never grants it.
use autoference_core::runtime::{
    trust::{RuntimeClosure, TrustDecision, TrustLookup, TrustState},
    RuntimeError, REVIEWED_REVISION,
};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use std::time::Duration;

const APP_ID: i64 = 0x41555254; // AURT
const VERSION: i64 = 1;
const SCHEMA: &str = "CREATE TABLE runtime_trust(
    identity TEXT PRIMARY KEY NOT NULL
        CHECK(length(identity)=64 AND identity NOT GLOB '*[^0-9a-f]*'),
    state TEXT NOT NULL CHECK(state IN ('locally_trusted','revoked')),
    backend TEXT CHECK(backend IS NULL OR (length(backend) BETWEEN 1 AND 32
        AND backend NOT GLOB '*[^0-9a-z._-]*')),
    claimed_revision TEXT CHECK(claimed_revision IS NULL OR (length(claimed_revision) BETWEEN 1 AND 64
        AND claimed_revision NOT GLOB '*[^0-9a-z._-]*')),
    decided_day TEXT NOT NULL
        CHECK(decided_day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    CHECK(state='revoked' OR (backend IS NOT NULL AND claimed_revision IS NOT NULL))
    ) STRICT";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TrustStoreError {
    WrongSchema,
    InvalidInput,
    /// The identity is revoked; revocation is terminal.
    Revoked,
    Unavailable,
}

impl From<rusqlite::Error> for TrustStoreError {
    fn from(_: rusqlite::Error) -> Self {
        Self::Unavailable
    }
}

fn token(value: &str, max: usize) -> bool {
    (1..=max).contains(&value.len())
        && value.bytes().all(|b| b.is_ascii_digit() || b.is_ascii_lowercase() || b"._-".contains(&b))
}

fn identity_ok(identity: &str) -> bool {
    identity.len() == 64 && identity.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The caller opens the app-private database; this creates the table on an
/// empty database and otherwise requires the exact schema.
pub struct RuntimeTrustStore {
    conn: Connection,
}

impl RuntimeTrustStore {
    pub fn open(mut conn: Connection) -> Result<Self, TrustStoreError> {
        conn.busy_timeout(Duration::from_millis(250))?;
        conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;")?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let id: (i64, i64) = (
            tx.query_row("PRAGMA application_id", [], |r| r.get(0))?,
            tx.query_row("PRAGMA user_version", [], |r| r.get(0))?,
        );
        let objects: i64 = tx.query_row("SELECT COUNT(*) FROM sqlite_schema", [], |r| r.get(0))?;
        match id {
            (0, 0) if objects == 0 => {
                tx.execute_batch(SCHEMA)?;
                tx.pragma_update(None, "application_id", APP_ID)?;
                tx.pragma_update(None, "user_version", VERSION)?;
            }
            (APP_ID, VERSION) => {}
            _ => return Err(TrustStoreError::WrongSchema),
        }
        // The table plus its primary-key index, with the exact declaration.
        let exact: bool = tx.query_row(
            "SELECT COUNT(*)=2 AND COUNT(*) FILTER (WHERE type='table' AND name='runtime_trust' AND sql=?1)=1
             FROM sqlite_schema",
            [SCHEMA],
            |r| r.get(0),
        )?;
        if !exact {
            return Err(TrustStoreError::WrongSchema);
        }
        tx.commit()?;
        Ok(Self { conn })
    }

    /// The application's store file; its folder is created private (0700)
    /// if missing. An existing folder is used as it is, never changed.
    pub fn open_at(path: &std::path::Path) -> Result<Self, TrustStoreError> {
        let mut folder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
        folder.recursive(true).create(path.parent().ok_or(TrustStoreError::Unavailable)?).map_err(|_| TrustStoreError::Unavailable)?;
        Self::open(Connection::open(path)?)
    }

    /// `Unverified` when no decision is recorded.
    pub fn state(&self, identity: &str) -> Result<TrustState, TrustStoreError> {
        Ok(self.decision_of(identity)?.state)
    }

    fn decision_of(&self, identity: &str) -> Result<TrustDecision, TrustStoreError> {
        if !identity_ok(identity) {
            return Err(TrustStoreError::InvalidInput);
        }
        let row: Option<(String, Option<String>)> = self.conn.query_row(
            "SELECT state, claimed_revision FROM runtime_trust WHERE identity=?1",
            [identity],
            |r| Ok((r.get(0)?, r.get(1)?)),
        ).optional()?;
        Ok(match row {
            None => TrustDecision { state: TrustState::Unverified, claimed_revision: None },
            Some((state, claimed_revision)) => TrustDecision {
                state: match state.as_str() {
                    "locally_trusted" => TrustState::LocallyTrusted,
                    "revoked" => TrustState::Revoked,
                    _ => return Err(TrustStoreError::WrongSchema),
                },
                claimed_revision,
            },
        })
    }

    /// ADR-009: the only way to `LocallyTrusted`. `offer` must be the one
    /// Autoference made from a closure it inspected and showed the user;
    /// `answer` is the user's reply. Refuses without confirmation or for
    /// any identity other than the offered one, and then stores nothing.
    pub fn grant(&self, offer: Option<TrustOffer>, answer: Answer) -> Result<(), GrantError> {
        let offer = offer.ok_or(GrantError::Unknown)?;
        if answer.identity != offer.identity {
            return Err(GrantError::Unknown);
        }
        if !answer.confirmed {
            return Err(GrantError::NotConfirmed);
        }
        self.record_local_trust(&offer.identity, TrustOffer::BACKEND, REVIEWED_REVISION).map_err(GrantError::Store)
    }

    /// `claimed_revision` is the user's declaration, checked later against
    /// the reviewed revision; never evidence. Refuses a revoked identity.
    fn record_local_trust(&self, identity: &str, backend: &str, claimed_revision: &str) -> Result<(), TrustStoreError> {
        if !identity_ok(identity) || !token(backend, 32) || !token(claimed_revision, 64) {
            return Err(TrustStoreError::InvalidInput);
        }
        let changed = self.conn.execute(
            "INSERT INTO runtime_trust VALUES(?1,'locally_trusted',?2,?3,date('now'))
             ON CONFLICT(identity) DO UPDATE SET backend=excluded.backend,
                claimed_revision=excluded.claimed_revision, decided_day=excluded.decided_day
             WHERE runtime_trust.state<>'revoked'",
            params![identity, backend, claimed_revision],
        )?;
        if changed != 1 {
            return Err(TrustStoreError::Revoked);
        }
        Ok(())
    }

    /// Every copy that may still start, by day of the decision (newest first) and
    /// then by identity: each as identity, backend, declared revision and day.
    pub fn trusted(&self) -> Result<Vec<[String; 4]>, TrustStoreError> {
        let mut rows = self.conn.prepare("SELECT identity, backend, claimed_revision, decided_day FROM runtime_trust
             WHERE state='locally_trusted' ORDER BY decided_day DESC, identity")?;
        let rows = rows.query_map([], |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?]))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Terminal: an unknown identity is recorded as revoked too.
    pub fn revoke(&self, identity: &str) -> Result<(), TrustStoreError> {
        if !identity_ok(identity) {
            return Err(TrustStoreError::InvalidInput);
        }
        self.conn.execute(
            "INSERT INTO runtime_trust VALUES(?1,'revoked',NULL,NULL,date('now'))
             ON CONFLICT(identity) DO UPDATE SET state='revoked', decided_day=excluded.decided_day
             WHERE runtime_trust.state<>'revoked'",
            [identity],
        )?;
        Ok(())
    }
}

/// One closure identity shown to the user for an explicit decision, with
/// the backend and revision the grant will declare. Made only from a
/// closure Autoference inspected; never from an identity string.
#[derive(Debug, PartialEq)]
pub struct TrustOffer {
    identity: String,
}

impl TrustOffer {
    pub const BACKEND: &'static str = "llama.cpp";
    pub const REVISION: &'static str = REVIEWED_REVISION;

    pub fn new(closure: &RuntimeClosure) -> Self {
        Self { identity: closure.identity().to_owned() }
    }

    /// The closure digest the user confirms.
    pub fn identity(&self) -> &str {
        &self.identity
    }
}

/// The user's reply to a `TrustOffer`: the digest it was shown and whether
/// the user confirmed that this is their own decision, not a signature.
pub struct Answer<'a> {
    pub identity: &'a str,
    pub confirmed: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GrantError {
    /// No offer is pending, or the answer names another identity.
    Unknown,
    NotConfirmed,
    Store(TrustStoreError),
}

/// The application's store file name, in its configuration folder.
pub const STORE_FILE: &str = "runtime-trust-v1.sqlite3";

/// Autoference's runtime folder below the platform's local application data
/// folder (`$XDG_DATA_HOME`, `%LOCALAPPDATA%`, `~/Library/Application
/// Support`): imported runtimes in `runtimes`, the trust store and the run
/// journal beside them. Open it with `trust::private_folder`.
pub fn runtime_root(local_data: &std::path::Path) -> std::path::PathBuf {
    local_data.join(if cfg!(target_os = "linux") { "autoference" } else { "Autoference" })
}

/// Autoference's own folder in the folder a person picked. It is created for
/// them, so nobody has to prepare one that only they can open. Picking a
/// folder that already is one keeps it, with its trust decisions.
pub fn own_folder(picked: &std::path::Path) -> std::path::PathBuf {
    let own = runtime_root(picked);
    // Also when it no longer passes: the walk then refuses it by name, and no revocation is left behind unseen.
    let used = picked.join(STORE_FILE).symlink_metadata().is_ok();
    let named = || picked.file_name() == own.file_name() && autoference_core::runtime::trust::probe_private_folder(picked).is_ok();
    if used || named() { picked.into() } else { own }
}

/// What helps when a folder above `refused` is open to a group or to everyone:
/// the person's own home folder when it passes, or closing that home folder
/// when it alone is the cause. Only reads; the person decides and acts.
#[cfg(target_os = "linux")]
pub fn folder_advice(refused: &std::path::Path, home: &std::path::Path) -> Option<&'static str> {
    use std::os::unix::fs::MetadataExt;
    if autoference_core::runtime::trust::probe_private_folder(&runtime_root(home)).is_ok() {
        return Some("home_folder");
    }
    let home = home.canonicalize().ok()?;
    let refused = refused.ancestors().find_map(|part| part.canonicalize().ok())?;
    let open = |path: &std::path::Path| std::fs::metadata(path).map_or(true, |stat| stat.mode() & 0o022 != 0);
    let own = std::fs::metadata(&home).ok()?.uid() == rustix::process::geteuid().as_raw();
    (own && refused.starts_with(&home) && open(&home) && !home.ancestors().skip(1).any(open)).then_some("home_mode")
}

/// Largest runtime closure Autoference imports and hashes.
pub const MAX_RUNTIME_BYTES: u64 = 2 << 30;

/// Import and keep an inspected private copy with its libraries and offer
/// its identity. The source is read only. On Linux the strict ancestor rules
/// apply to the destination, created with mode 0700 if missing.
#[cfg(any(target_os = "linux", windows))]
pub fn offer_import(
    runtime: &std::path::Path,
    runtimes: &std::path::Path,
    deadline: std::time::Instant,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<(TrustOffer, autoference_core::runtime::import::ImportedRuntime), RuntimeError> {
    let (offer, staged) = stage_offer(runtime, runtimes, deadline, cancel)?;
    Ok((offer, staged.keep()))
}

/// Inspect a fresh private copy. Dropping the stage discards that copy
/// without granting trust.
#[cfg(target_os = "linux")]
pub fn stage_offer(
    runtime: &std::path::Path,
    runtimes: &std::path::Path,
    deadline: std::time::Instant,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<(TrustOffer, autoference_core::runtime::import::StagedRuntime), RuntimeError> {
    use autoference_core::runtime::{import::stage_checked, trust::{private_folder, ClosureError}};
    let io = |_| RuntimeError::Closure(ClosureError::Io);
    let name = runtime.file_name().and_then(|name| name.to_str()).ok_or(RuntimeError::Closure(ClosureError::InvalidName))?;
    // A non-directory fails at the first openat below it.
    let source = std::fs::File::open(runtime.parent().ok_or(RuntimeError::Closure(ClosureError::Io))?).map_err(io)?;
    // Checked before anything is created or copied.
    let destination = private_folder(runtimes)?;
    let (held, closure) = stage_checked(&source, name, &destination, MAX_RUNTIME_BYTES, cancel, |directory, executable| {
        RuntimeClosure::inspect(directory.try_clone().map_err(io)?, executable, MAX_RUNTIME_BYTES, deadline, cancel)
    })?;
    Ok((TrustOffer::new(&closure), held))
}

/// The same on Windows. `runtimes` is created for this user only if missing.
#[cfg(windows)]
pub fn stage_offer(
    runtime: &std::path::Path,
    runtimes: &std::path::Path,
    deadline: std::time::Instant,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<(TrustOffer, autoference_core::runtime::import::StagedRuntime), RuntimeError> {
    use autoference_core::runtime::{import::{stage_checked, open_fixed}, trust::{private_folder_at, ClosureError}};
    let name = runtime.file_name().and_then(|name| name.to_str()).ok_or(RuntimeError::Closure(ClosureError::InvalidName))?;
    let source = runtime.parent().ok_or(RuntimeError::Closure(ClosureError::Io))?;
    let (_held, runtimes) = private_folder_at(runtimes)?;
    let (staged, offer) = stage_checked(source, name, &runtimes, MAX_RUNTIME_BYTES, cancel, |directory, folder| {
        let executable = open_fixed(&folder.join(name))?;
        let held = directory.try_clone().map_err(|_| RuntimeError::Closure(ClosureError::Io))?;
        let closure = RuntimeClosure::inspect_copy(held, folder.to_owned(), name, MAX_RUNTIME_BYTES, deadline, cancel)?;
        Ok((executable, TrustOffer::new(&closure)))
    })?;
    Ok((offer, staged))
}

impl TrustLookup for RuntimeTrustStore {
    fn decision(&self, identity: &str) -> Result<TrustDecision, RuntimeError> {
        self.decision_of(identity).map_err(|_| RuntimeError::TrustUnavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const ID: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const REVISION: &str = autoference_core::runtime::REVIEWED_REVISION;

    struct Db(PathBuf);
    impl Db {
        fn new() -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static SEQ: AtomicU64 = AtomicU64::new(0);
            Self(std::env::temp_dir().join(format!(
                "autoference-trust-store-{}-{}.sqlite", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed),
            )))
        }
        fn open(&self) -> RuntimeTrustStore {
            RuntimeTrustStore::open(Connection::open(&self.0).unwrap()).unwrap()
        }
    }
    impl Drop for Db {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0).or_else(|_| std::fs::remove_dir_all(&self.0));
        }
    }

    #[test]
    fn decisions_persist_across_reopen_without_paths() {
        let db = Db::new();
        let store = db.open();
        assert_eq!(store.state(ID), Ok(TrustState::Unverified));
        store.record_local_trust(ID, "llama.cpp", REVISION).unwrap();
        drop(store);
        let store = db.open();
        assert_eq!(store.state(ID), Ok(TrustState::LocallyTrusted));
        let decision = store.decision(ID).unwrap();
        assert_eq!(decision.claimed_revision.as_deref(), Some(REVISION));
        let day: String = store.conn.query_row("SELECT decided_day FROM runtime_trust", [], |r| r.get(0)).unwrap();
        assert_eq!(day.len(), 10);
        // Found again without knowing the identity, until the trust is revoked.
        assert_eq!(store.trusted().unwrap(), [[ID.to_owned(), "llama.cpp".into(), REVISION.into(), day]]);
        store.revoke(&"b".repeat(64)).unwrap();
        assert_eq!(store.trusted().unwrap().len(), 1);
        store.revoke(ID).unwrap();
        assert!(store.trusted().unwrap().is_empty());
        // Path-like input never reaches the store.
        assert_eq!(store.record_local_trust(ID, "/opt/runtime", REVISION), Err(TrustStoreError::InvalidInput));
        assert_eq!(store.record_local_trust("not-an-identity", "llama.cpp", REVISION), Err(TrustStoreError::InvalidInput));
    }

    #[test]
    fn revocation_is_terminal() {
        let db = Db::new();
        let store = db.open();
        store.record_local_trust(ID, "llama.cpp", REVISION).unwrap();
        store.revoke(ID).unwrap();
        assert_eq!(store.state(ID), Ok(TrustState::Revoked));
        assert_eq!(store.record_local_trust(ID, "llama.cpp", REVISION), Err(TrustStoreError::Revoked));
        store.revoke(ID).unwrap();
        assert_eq!(db.open().state(ID), Ok(TrustState::Revoked));
        // An unknown identity can be revoked before it is ever trusted.
        let other = &"f".repeat(64);
        store.revoke(other).unwrap();
        assert_eq!(store.record_local_trust(other, "llama.cpp", REVISION), Err(TrustStoreError::Revoked));
    }

    /// A private folder under `XDG_RUNTIME_DIR` (else beside the test
    /// binary), since a sticky shared temp dir fails the ancestor walk.
    #[cfg(target_os = "linux")]
    fn private_dir(tag: &str, mode: u32) -> Db {
        use std::os::unix::fs::DirBuilderExt;
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|dir| dir.is_dir())
            .unwrap_or_else(|| std::env::current_exe().unwrap().parent().unwrap().to_owned());
        let dir = base.join(format!("autoference-grant-{tag}-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
        std::fs::DirBuilder::new().mode(mode).create(&dir).unwrap();
        std::fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
        Db(dir)
    }

    #[cfg(target_os = "linux")]
    fn closure(dir: &Db) -> RuntimeClosure {
        use std::os::unix::fs::PermissionsExt;
        let runtime = dir.0.join("server");
        std::fs::write(&runtime, b"fixture-runtime").unwrap();
        std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700)).unwrap();
        RuntimeClosure::inspect(std::fs::File::open(&dir.0).unwrap(), &std::fs::File::open(&runtime).unwrap(), 1024,
            std::time::Instant::now() + Duration::from_secs(5), &std::sync::atomic::AtomicBool::new(false)).unwrap()
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_grant_needs_the_offered_identity_and_a_confirmation_then_revoke_blocks_launch() {
        let dir = private_dir("store", 0o700);
        let store = RuntimeTrustStore::open_at(&dir.0.join("app").join("trust.sqlite")).unwrap();
        let closure = closure(&dir);
        let id = closure.identity().to_owned();
        let offer = || Some(TrustOffer::new(&closure));
        let answer = |identity, confirmed| Answer { identity, confirmed };
        let unverified = Err(RuntimeError::Untrusted(TrustState::Unverified));
        // Refusals store nothing: the closure still may not launch.
        assert_eq!(store.grant(offer(), answer(&id, false)), Err(GrantError::NotConfirmed));
        assert_eq!(store.grant(None, answer(&id, true)), Err(GrantError::Unknown));
        let other = "f".repeat(64);
        assert_eq!(store.grant(offer(), answer(&other, true)), Err(GrantError::Unknown));
        assert_eq!(store.state(&id), Ok(TrustState::Unverified));
        assert_eq!(RuntimeClosure::trust(closure_again(&dir), &store).map(|_| ()), unverified);
        store.grant(offer(), answer(&id, true)).unwrap();
        assert_eq!(store.decision(&id).unwrap().claimed_revision.as_deref(), Some(TrustOffer::REVISION));
        assert_eq!(closure_again(&dir).trust(&store).map(|runtime| runtime.state()), Ok(TrustState::LocallyTrusted));
        store.revoke(&id).unwrap();
        assert_eq!(closure_again(&dir).trust(&store).map(|_| ()), Err(RuntimeError::Untrusted(TrustState::Revoked)));
        assert_eq!(store.grant(offer(), answer(&id, true)), Err(GrantError::Store(TrustStoreError::Revoked)));
    }

    #[cfg(target_os = "linux")]
    fn closure_again(dir: &Db) -> RuntimeClosure {
        RuntimeClosure::inspect(std::fs::File::open(&dir.0).unwrap(), &std::fs::File::open(dir.0.join("server")).unwrap(), 1024,
            std::time::Instant::now() + Duration::from_secs(5), &std::sync::atomic::AtomicBool::new(false)).unwrap()
    }

    #[cfg(any(target_os = "linux", windows))]
    #[test]
    fn expired_inspection_discards_only_the_new_copy() {
        use std::{fs, sync::atomic::AtomicBool, time::Instant};
        #[cfg(target_os = "linux")]
        let root = private_dir("expired", 0o700);
        #[cfg(windows)]
        let root = Db::new();
        #[cfg(windows)]
        autoference_core::runtime::trust::private_folder(&root.0).unwrap();
        let source = root.0.join("server.exe");
        fs::copy(std::env::current_exe().unwrap(), &source).unwrap();
        let runtimes = root.0.join("runtimes");
        let cancel = AtomicBool::new(false);
        let (_, held) = offer_import(&source, &runtimes, Instant::now() + Duration::from_secs(60), &cancel).unwrap();
        let previous = fs::read_dir(&runtimes).unwrap().next().unwrap().unwrap().path();
        for _ in 0..2 {
            let result = offer_import(&source, &runtimes, Instant::now(), &cancel);
            assert!(matches!(result, Err(RuntimeError::Identity(_))));
            assert_eq!(fs::read_dir(&runtimes).unwrap().count(), 1);
            assert!(previous.join("server.exe").is_file() && source.is_file());
        }
        assert!(held.executable.metadata().unwrap().is_file());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn dropping_a_staged_offer_removes_only_its_fresh_copy() {
        use std::{fs, sync::atomic::AtomicBool, time::Instant};
        let root = private_dir("staged", 0o700);
        let source = root.0.join("server");
        fs::copy(std::env::current_exe().unwrap(), &source).unwrap();
        let runtimes = root.0.join("runtimes");
        let cancel = AtomicBool::new(false);
        let stage = || stage_offer(&source, &runtimes, Instant::now() + Duration::from_secs(60), &cancel).unwrap();
        let (_, first) = stage();
        let kept = first.keep();
        let previous = fs::read_dir(&runtimes).unwrap().next().unwrap().unwrap().path();
        drop(kept);
        let (_, pending) = stage();
        assert_eq!(fs::read_dir(&runtimes).unwrap().count(), 2);
        drop(pending);
        assert_eq!(fs::read_dir(&runtimes).unwrap().count(), 1);
        assert!(previous.join("server").is_file() && source.is_file());
    }

    /// The offer names the protected copy: a 0775 source that the strict
    /// rules refuse in place is imported, and only the copy is inspected.
    #[cfg(target_os = "linux")]
    #[test]
    fn an_import_offers_the_identity_of_the_protected_copy() {
        use std::os::unix::fs::PermissionsExt;
        let source = private_dir("source", 0o775);
        std::fs::copy(std::env::current_exe().unwrap(), source.0.join("server")).unwrap();
        std::fs::set_permissions(source.0.join("server"), std::fs::Permissions::from_mode(0o775)).unwrap();
        let target = private_dir("target", 0o700);
        let runtimes = target.0.join("runtimes");
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        let (offer, held) = offer_import(&source.0.join("server"), &runtimes, deadline, &cancel).unwrap();
        let [copy] = &std::fs::read_dir(&runtimes).unwrap().map(|e| e.unwrap().path()).collect::<Vec<_>>()[..] else { panic!() };
        let copied = RuntimeClosure::inspect(std::fs::File::open(copy).unwrap(), &std::fs::File::open(copy.join("server")).unwrap(),
            MAX_RUNTIME_BYTES, deadline, &cancel).unwrap();
        assert_eq!(offer.identity(), copied.identity());
        // The held handles name the copy, so a later run needs no path.
        let again = RuntimeClosure::inspect(held.directory, &held.executable, MAX_RUNTIME_BYTES, deadline, &cancel).unwrap();
        assert_eq!(again.identity(), offer.identity());
        assert_eq!(std::fs::metadata(&runtimes).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(std::fs::metadata(source.0.join("server")).unwrap().permissions().mode() & 0o777, 0o775);
        assert!(offer_import(&source.0.join("missing"), &runtimes, deadline, &cancel).is_err());
        // A group-writable ancestor refuses before anything is copied.
        use autoference_core::runtime::trust::ClosureError;
        std::fs::set_permissions(&target.0, std::fs::Permissions::from_mode(0o720)).unwrap();
        let refused = offer_import(&source.0.join("server"), &runtimes, deadline, &cancel).err();
        assert_eq!(refused, Some(RuntimeError::Closure(ClosureError::AncestorGroupWritable)));
        std::fs::set_permissions(&target.0, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(std::fs::read_dir(&runtimes).unwrap().count(), 1, "a refused import left a copy");
    }

    #[test]
    fn the_runtime_root_uses_the_owner_named_folder() {
        let root = runtime_root(std::path::Path::new("/data"));
        let name = if cfg!(target_os = "linux") { "autoference" } else { "Autoference" };
        assert_eq!(root, std::path::Path::new("/data").join(name));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_picked_folder_gets_a_private_folder_and_an_open_home_gets_advice() {
        use autoference_core::runtime::trust;
        use std::os::unix::fs::PermissionsExt;
        let set = |path: &std::path::Path, mode| std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        let mode = |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        let home = private_dir("home", 0o755);
        // `mkdir -p` under umask 002 leaves this: the standard folder is refused, the home folder is not.
        let share = home.0.join("share");
        std::fs::create_dir(&share).unwrap();
        set(&share, 0o775);
        assert!(trust::probe_private_folder(&runtime_root(&share)).is_err());
        assert_eq!(folder_advice(&share, &home.0), Some("home_folder"));
        let own = own_folder(&home.0);
        assert_eq!(own, home.0.join("autoference"));
        assert!(!own.exists(), "advice only reads");
        trust::private_folder(&own).unwrap();
        assert_eq!((mode(&own), mode(&home.0)), (0o700, 0o755));
        assert_eq!(own_folder(&own), own);
        // Someone's own folder of that name is not taken over.
        set(&own, 0o755);
        assert_eq!(own_folder(&own), own.join("autoference"));
        set(&own, 0o700);
        // A folder of any name that already holds the trust decisions stays in use.
        let used = home.0.join("private");
        std::fs::create_dir(&used).unwrap();
        set(&used, 0o700);
        assert_eq!(own_folder(&used), used.join("autoference"));
        std::fs::write(used.join(STORE_FILE), "").unwrap();
        for mode in [0o700, 0o755] {
            set(&used, mode);
            assert_eq!(own_folder(&used), used);
        }
        for open in [0o770, 0o777] {
            set(&home.0, open);
            assert_eq!(folder_advice(&share, &home.0), Some("home_mode"));
            assert_eq!(folder_advice(std::path::Path::new("/elsewhere"), &home.0), None, "closing the home folder would not help");
            assert!(trust::private_folder(&own_folder(&home.0)).is_err());
            assert_eq!(mode(&home.0), open, "the home folder is never changed");
        }
        // The open folder is above the home folder: closing the home folder would not help.
        let inner = home.0.join("inner");
        std::fs::create_dir(&inner).unwrap();
        for mode in [0o700, 0o770] {
            set(&inner, mode);
            assert_eq!(folder_advice(&inner, &inner), None);
        }
    }

    #[test]
    fn a_foreign_database_is_refused() {
        let db = Db::new();
        Connection::open(&db.0).unwrap().execute_batch("CREATE TABLE unrelated(n INTEGER)").unwrap();
        assert!(matches!(RuntimeTrustStore::open(Connection::open(&db.0).unwrap()), Err(TrustStoreError::WrongSchema)));
    }
}
