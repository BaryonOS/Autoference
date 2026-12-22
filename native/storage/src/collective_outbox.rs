//! Durable one-slot outbox for an explicitly acknowledged closed fixture.
use autoference_core::{
    collective_fixture::{
        check_fixture_receipt_lookup, check_fixture_submit_receipt, FixtureReceiptLookup,
    },
    participation::{Disclosure, FixtureParticipation, FixtureRequest, Phase},
};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior};
use std::fmt::Write;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const APP_ID: i64 = 0x41464f42;
const VERSION: i64 = 1;
const LEASE_SECONDS: u64 = 10;
const MAX_DB_BYTES: u64 = 64 * 1024;
const SCHEMA: &str = "CREATE TABLE outbox(
    slot INTEGER PRIMARY KEY CHECK(slot = 1),
    state TEXT NOT NULL CHECK(state IN ('pending', 'claimed', 'received', 'withdrawn')),
    binding BLOB,
    lease_until INTEGER,
    CHECK((state = 'withdrawn' AND binding IS NULL) OR
          (state != 'withdrawn' AND binding IS NOT NULL AND length(binding) = 72)),
    CHECK((state = 'claimed' AND lease_until IS NOT NULL AND lease_until > 0) OR
          (state != 'claimed' AND lease_until IS NULL))
) STRICT";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutboxState {
    Empty,
    Pending,
    Claimed,
    Received,
    Withdrawn,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutboxError {
    Unavailable,
    Refused,
    InvalidReceipt,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReceiptEffect {
    Missing,
    Recorded,
    Duplicate,
}

impl From<rusqlite::Error> for OutboxError {
    fn from(_: rusqlite::Error) -> Self {
        Self::Unavailable
    }
}

struct Row {
    state: OutboxState,
    lease: Option<i64>,
}

pub struct FixtureOutbox {
    path: PathBuf,
    binding: Vec<u8>,
    expected: String,
    participation: FixtureParticipation,
    active: Option<(i64, FixtureRequest)>,
    withdrawal_requested: bool,
}

impl FixtureOutbox {
    /// The sample digest is the independently expected closed fixture receipt.
    pub fn new(path: PathBuf, disclosure: Disclosure) -> Self {
        let sample = disclosure.sample_digest();
        let mut expected = String::with_capacity(64);
        for byte in sample {
            let _ = write!(expected, "{byte:02x}");
        }
        let mut binding = Vec::with_capacity(72);
        binding.extend(disclosure.terms_revision().to_be_bytes());
        binding.extend(disclosure.schema_revision().to_be_bytes());
        binding.extend(disclosure.notice_digest());
        binding.extend(sample);
        Self {
            path,
            binding,
            expected,
            participation: FixtureParticipation::new(disclosure),
            active: None,
            withdrawal_requested: false,
        }
    }

    /// The caller explicitly selects the closed software fixture. Every process
    /// starts with a fresh in-memory lifecycle and no claim ownership.
    pub fn acknowledge_fixture(&mut self, now: u64) -> Result<(), OutboxError> {
        if self.withdrawal_requested || self.state()? == OutboxState::Withdrawn {
            return Err(OutboxError::Refused);
        }
        self.active = None;
        // The closed fixture stands for someone who already joined.
        self.participation.join();
        let preview = self
            .participation
            .preview_fixture(now)
            .ok_or(OutboxError::Refused)?;
        if !self.participation.accept_fixture(&preview, now, 60) {
            return Err(OutboxError::Refused);
        }
        self.participation.set_fixture_service_available(now, true);
        Ok(())
    }

    fn require_grant(&mut self, now: u64) -> Result<(), OutboxError> {
        if !self.withdrawal_requested
            && self.participation.view(now).phase == Phase::FixtureAccepted
        {
            Ok(())
        } else {
            Err(OutboxError::Refused)
        }
    }

    fn connect(&self, create: bool) -> Result<Option<Connection>, OutboxError> {
        let parent = self.path.parent().ok_or(OutboxError::Unavailable)?;
        let name = self.path.file_name().ok_or(OutboxError::Unavailable)?;
        let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW;
        match self.path.symlink_metadata() {
            Ok(meta) if meta.is_file() && meta.len() <= MAX_DB_BYTES => {}
            Err(error) if error.kind() == ErrorKind::NotFound && !create => return Ok(None),
            Err(error) if error.kind() == ErrorKind::NotFound => {
                std::fs::create_dir_all(parent).map_err(|_| OutboxError::Unavailable)?;
                flags |= OpenFlags::SQLITE_OPEN_CREATE;
            }
            _ => return Err(OutboxError::Unavailable),
        }
        // The OS-provided app directory may have an alias (for example
        // macOS /var). Resolve its directory while keeping NOFOLLOW on the DB.
        let directory = std::fs::canonicalize(parent).map_err(|_| OutboxError::Unavailable)?;
        let mut conn = Connection::open_with_flags(directory.join(name), flags)?;
        conn.busy_timeout(Duration::from_millis(250))?;
        let deadline = Instant::now() + Duration::from_millis(350);
        conn.progress_handler(1000, Some(move || Instant::now() >= deadline))?;
        conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;")?;
        let journal: String = conn.pragma_query_value(None, "journal_mode", |r| r.get(0))?;
        if journal != "delete" {
            return Err(OutboxError::Unavailable);
        }
        Ok(Some(conn))
    }

    fn transaction<T>(
        &self,
        create: bool,
        operation: impl FnOnce(&Transaction<'_>) -> Result<T, OutboxError>,
    ) -> Result<Option<T>, OutboxError> {
        let Some(mut conn) = self.connect(create)? else {
            return Ok(None);
        };
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let id = tx.pragma_query_value(None, "application_id", |r| r.get::<_, i64>(0))?;
        let version = tx.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))?;
        let count: i64 = tx.query_row("SELECT COUNT(*) FROM sqlite_schema", [], |r| r.get(0))?;
        if create && (id, version, count) == (0, 0, 0) {
            tx.execute_batch(SCHEMA)?;
            tx.pragma_update(None, "application_id", APP_ID)?;
            tx.pragma_update(None, "user_version", VERSION)?;
        } else {
            let sql: String = tx.query_row(
                "SELECT sql FROM sqlite_schema WHERE name='outbox' AND type='table'",
                [],
                |r| r.get(0),
            )?;
            if (id, version, count) != (APP_ID, VERSION, 1) || sql != SCHEMA {
                return Err(OutboxError::Unavailable);
            }
        }
        let result = operation(&tx)?;
        tx.commit()?;
        Ok(Some(result))
    }

    fn row(&self, tx: &Transaction<'_>) -> Result<Row, OutboxError> {
        let row: Option<(String, Option<Vec<u8>>, Option<i64>)> = tx
            .query_row(
                "SELECT state, binding, lease_until FROM outbox WHERE slot = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let (state, lease) = match row {
            None => (OutboxState::Empty, None),
            Some((state, None, None)) if state == "withdrawn" => (OutboxState::Withdrawn, None),
            Some((state, Some(binding), lease)) if binding == self.binding => {
                match (state.as_str(), lease) {
                    ("pending", None) => (OutboxState::Pending, None),
                    ("claimed", Some(until)) if until > 0 => (OutboxState::Claimed, Some(until)),
                    ("received", None) => (OutboxState::Received, None),
                    _ => return Err(OutboxError::Unavailable),
                }
            }
            _ => return Err(OutboxError::Refused),
        };
        Ok(Row { state, lease })
    }

    pub fn state(&self) -> Result<OutboxState, OutboxError> {
        Ok(self
            .transaction(false, |tx| Ok(self.row(tx)?.state))?
            .unwrap_or(OutboxState::Empty))
    }

    pub fn enqueue(&mut self, now: u64) -> Result<OutboxState, OutboxError> {
        self.require_grant(now)?;
        self.transaction(true, |tx| match self.row(tx)?.state {
            OutboxState::Empty => {
                tx.execute(
                    "INSERT INTO outbox VALUES (1, 'pending', ?1, NULL)",
                    [&self.binding],
                )?;
                Ok(OutboxState::Pending)
            }
            OutboxState::Withdrawn => Err(OutboxError::Refused),
            existing => Ok(existing),
        })?
        .ok_or(OutboxError::Unavailable)
    }

    pub fn claim(&mut self, now: u64) -> Result<(), OutboxError> {
        self.require_grant(now)?;
        let at = i64::try_from(now).map_err(|_| OutboxError::Refused)?;
        let until = at
            .checked_add(LEASE_SECONDS as i64)
            .ok_or(OutboxError::Refused)?;
        if self
            .active
            .as_ref()
            .is_some_and(|(previous, _)| at >= *previous)
        {
            if let Some((_, request)) = self.active.take() {
                self.participation.finish_fixture_request(now, &request);
            }
        }
        let request = self
            .participation
            .begin_fixture_request(now)
            .ok_or(OutboxError::Refused)?;
        let claimed = self.transaction(false, |tx| {
            let row = self.row(tx)?;
            if row.state != OutboxState::Pending && !row.lease.is_some_and(|lease| at >= lease) {
                return Err(OutboxError::Refused);
            }
            tx.execute("UPDATE outbox SET state='claimed', lease_until=?1", [until])?;
            Ok(())
        });
        match claimed {
            Ok(Some(())) => {
                self.active = Some((until, request));
                Ok(())
            }
            result => {
                self.participation.finish_fixture_request(now, &request);
                result?.ok_or(OutboxError::Refused)
            }
        }
    }

    pub fn reconcile_submit(
        &mut self,
        now: u64,
        wire: &[u8],
    ) -> Result<ReceiptEffect, OutboxError> {
        if !check_fixture_submit_receipt(wire, &self.expected) {
            return Err(OutboxError::InvalidReceipt);
        }
        self.reconcile(now, FixtureReceiptLookup::MatchesExpected)
    }

    pub fn reconcile_lookup(
        &mut self,
        now: u64,
        wire: &[u8],
    ) -> Result<ReceiptEffect, OutboxError> {
        let observation = check_fixture_receipt_lookup(wire, &self.expected)
            .ok_or(OutboxError::InvalidReceipt)?;
        self.reconcile(now, observation)
    }

    fn reconcile(
        &mut self,
        now: u64,
        observation: FixtureReceiptLookup,
    ) -> Result<ReceiptEffect, OutboxError> {
        self.require_grant(now)?;
        let at = i64::try_from(now).map_err(|_| OutboxError::Refused)?;
        let effect = self
            .transaction(false, |tx| {
                let row = self.row(tx)?;
                if row.state == OutboxState::Received
                    && observation == FixtureReceiptLookup::MatchesExpected
                {
                    return Ok(ReceiptEffect::Duplicate);
                }
                let (until, _) = self.active.as_ref().ok_or(OutboxError::Refused)?;
                if row.lease != Some(*until) || at >= *until {
                    return Err(OutboxError::Refused);
                }
                if observation == FixtureReceiptLookup::Missing {
                    return Ok(ReceiptEffect::Missing);
                }
                tx.execute("UPDATE outbox SET state='received', lease_until=NULL", [])?;
                Ok(ReceiptEffect::Recorded)
            })?
            .ok_or(OutboxError::Refused)?;
        if effect != ReceiptEffect::Missing {
            if let Some((_, request)) = self.active.take() {
                self.participation.finish_fixture_request(now, &request);
            }
        }
        Ok(effect)
    }

    /// Cancel this session immediately. Report success only when the
    /// tombstone commits. On failure this session remains closed for retry.
    pub fn withdraw(&mut self) -> Result<(), OutboxError> {
        self.withdrawal_requested = true;
        self.participation.withdraw();
        self.active = None;
        self.transaction(true, |tx| {
            tx.execute("INSERT INTO outbox VALUES (1, 'withdrawn', NULL, NULL)
                        ON CONFLICT(slot) DO UPDATE SET state='withdrawn', binding=NULL, lease_until=NULL", [])?;
            Ok(())
        })?.ok_or(OutboxError::Unavailable)
    }
}
