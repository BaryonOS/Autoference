//! R04 runtime trust store (ADR-009): one local decision per runtime
//! closure identity. No path, file name, host or user name is stored; the
//! decision date is kept per calendar day (UTC) only. A missing row means
//! `Unverified`. `Verified` cannot be stored: no checked signature path
//! exists yet, and a content hash never grants it.
use autoference_core::runtime::{
    trust::{TrustDecision, TrustLookup, TrustState},
    RuntimeError,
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

    /// Record the user's explicit authorisation of one closure identity.
    /// `claimed_revision` is the user's declaration, checked later against
    /// the reviewed revision; never evidence. Refuses a revoked identity.
    pub fn record_local_trust(&self, identity: &str, backend: &str, claimed_revision: &str) -> Result<(), TrustStoreError> {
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
            let _ = std::fs::remove_file(&self.0);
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

    #[test]
    fn a_foreign_database_is_refused() {
        let db = Db::new();
        Connection::open(&db.0).unwrap().execute_batch("CREATE TABLE unrelated(n INTEGER)").unwrap();
        assert!(matches!(RuntimeTrustStore::open(Connection::open(&db.0).unwrap()), Err(TrustStoreError::WrongSchema)));
    }
}
