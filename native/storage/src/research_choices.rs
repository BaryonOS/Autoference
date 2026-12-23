//! What one person chose about research on this computer: membership, tests
//! and sharing are three separate choices and none is preselected. The time
//! used today is kept with them, so that one transaction compares it with the
//! limit. An own app-private database, because the preferences store accepts
//! only its first schema. No start or transmission.
use crate::reference_limit::TimeLimit;
use crate::workload_measurement::{check_schema, initialize, StoreError};
use autoference_core::workload::session::{MAX_MEMORY_CEILING_BYTES, MAX_RAM_RESERVE_BYTES};
use autoference_core::workload::{identity::workload_id, reviewed, Workload};
use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use std::ops::RangeInclusive;
use std::path::Path;

pub const MINUTES_PER_DAY: RangeInclusive<u32> = TimeLimit::MANUAL_MINUTES;
pub const MEMORY_CEILING_BYTES: RangeInclusive<u64> = reviewed::MEMORY_BYTES..=MAX_MEMORY_CEILING_BYTES;
/// The guard never keeps less free than the lower bound, and on a large
/// computer more.
pub const MEMORY_FREE_BYTES: RangeInclusive<u64> = 8 << 30..=MAX_RAM_RESERVE_BYTES;

const APP_ID: i64 = 0x4155_5243; // AURC
const SCHEMA: &str = "CREATE TABLE choices(
    slot INTEGER PRIMARY KEY CHECK(slot=1),
    joined INTEGER CHECK(joined IN (0,1)),
    tests INTEGER CHECK(tests IN (0,1)),
    kinds TEXT NOT NULL,
    minutes_per_day INTEGER NOT NULL,
    memory_ceiling_bytes INTEGER NOT NULL,
    memory_free_bytes INTEGER NOT NULL,
    sharing TEXT CHECK(sharing IN ('none','each-time','automatic')),
    used_day INTEGER NOT NULL,
    used_ms INTEGER NOT NULL CHECK(used_ms>=0),
    CHECK(joined IS 1 OR sharing IS NULL OR sharing='none')
    ) STRICT";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sharing {
    None,
    EachTime,
    Automatic,
}

impl Sharing {
    pub fn parse(key: &str) -> Option<Self> {
        [Self::None, Self::EachTime, Self::Automatic].into_iter().find(|s| s.key() == key)
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::EachTime => "each-time",
            Self::Automatic => "automatic",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Tests {
    pub kinds: Vec<Workload>,
    pub minutes_per_day: u32,
    pub memory_ceiling_bytes: u64,
    pub memory_free_bytes: u64,
}

impl Default for Tests {
    /// Limits to show before the person chooses; no kind of work is selected.
    fn default() -> Self {
        Self { kinds: vec![], minutes_per_day: TimeLimit::RECOMMENDED.minutes(),
            memory_ceiling_bytes: 256 << 20, memory_free_bytes: *MEMORY_FREE_BYTES.start() }
    }
}

/// The three levels on offer for a computer with this much memory, within the
/// bounds. Design choices, not measured.
pub fn levels(total_bytes: u64) -> [(&'static str, Tests); 3] {
    let within = |bytes: u64, bounds: RangeInclusive<u64>| bytes.clamp(*bounds.start(), *bounds.end());
    [("light", 30, 256, 2), ("middle", 60, 1024, 3), ("much", 180, 4096, 4)].map(|(name, minutes_per_day, mib, part)|
        (name, Tests { kinds: vec![], minutes_per_day,
            memory_ceiling_bytes: within(mib << 20, MEMORY_CEILING_BYTES),
            memory_free_bytes: within(total_bytes.div_ceil(part << 30) << 30, MEMORY_FREE_BYTES) }))
}

impl Tests {
    /// `None` for an unknown or repeated kind of work or a limit out of range.
    pub fn new<'a>(kinds: impl Iterator<Item = &'a str>, minutes_per_day: u32,
        memory_ceiling_bytes: u64, memory_free_bytes: u64) -> Option<Self> {
        let kinds = kinds.map(|id| reviewed::KINDS.into_iter().find(|k| workload_id(*k) == Some(id)))
            .collect::<Option<Vec<_>>>()?;
        (kinds.iter().enumerate().all(|(index, kind)| !kinds[..index].contains(kind))
            && MINUTES_PER_DAY.contains(&minutes_per_day)
            && MEMORY_CEILING_BYTES.contains(&memory_ceiling_bytes)
            && MEMORY_FREE_BYTES.contains(&memory_free_bytes))
            .then_some(Self { kinds, minutes_per_day, memory_ceiling_bytes, memory_free_bytes })
    }

    pub fn day_ms(&self) -> u64 { u64::from(self.minutes_per_day) * 60_000 }

    /// Whether work under `granted` still keeps to these kinds and memory limits.
    pub fn covers(&self, granted: &Self) -> bool {
        granted.kinds.iter().all(|kind| self.kinds.contains(kind))
            && self.memory_ceiling_bytes >= granted.memory_ceiling_bytes
            && self.memory_free_bytes <= granted.memory_free_bytes
    }
}

/// `None` is a choice that was never made.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Choices {
    pub joined: Option<bool>,
    pub tests_allowed: Option<bool>,
    pub tests: Tests,
    pub sharing: Option<Sharing>,
    /// UTC day, counted from 1970, of `used_ms`. Earlier days are not kept.
    pub used_day: i64,
    pub used_ms: u64,
}

impl Choices {
    pub fn used_on(&self, day: i64) -> u64 { if self.used_day == day { self.used_ms } else { 0 } }
}

/// Why a session may not start its next test.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Halt {
    /// Tests are off, or no longer allowed under the limits of the session.
    Changed,
    NoTime,
    Store(StoreError),
}

impl From<StoreError> for Halt {
    fn from(error: StoreError) -> Self { Self::Store(error) }
}

/// No file means that nothing was chosen. Anything unknown is an error, for
/// which the caller treats every choice as off.
pub fn load(path: &Path) -> Result<Choices, StoreError> {
    let Some(conn) = crate::open_read_only(path).map_err(|()| StoreError::Unavailable)? else {
        return Ok(Choices::default());
    };
    check_schema(&conn, APP_ID, &[SCHEMA])?;
    read(&conn)
}

/// As `load`; when that fails, once more in a way that may write, because only
/// that can undo a write that a crash interrupted.
pub fn load_repaired(path: &Path) -> Result<Choices, StoreError> {
    load(path).or_else(|_| {
        let mut found = Choices::default();
        change(path, |choices| { found = choices.clone(); Ok::<_, StoreError>(()) })?;
        Ok(found)
    })
}

/// Strict: the conversion of the library takes every number but zero as a yes.
fn yes_or_no(row: &Row, index: usize) -> rusqlite::Result<Option<bool>> {
    row.get::<_, Option<i64>>(index)?.map(|value| match value {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(rusqlite::Error::IntegralValueOutOfRange(index, value)),
    }).transpose()
}

fn read(conn: &Connection) -> Result<Choices, StoreError> {
    let row = conn.query_row("SELECT joined,tests,kinds,minutes_per_day,memory_ceiling_bytes,
        memory_free_bytes,sharing,used_day,used_ms FROM choices", [], |r| Ok((yes_or_no(r, 0)?, yes_or_no(r, 1)?,
            r.get::<_, String>(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get::<_, Option<String>>(6)?,
            r.get(7)?, r.get(8)?))).optional()?;
    let Some((joined, tests_allowed, kinds, minutes, ceiling, free, sharing, used_day, used)) = row else {
        return Ok(Choices::default());
    };
    let unsigned = |value: i64| u64::try_from(value).map_err(|_| StoreError::InvalidRecord);
    let tests = Tests::new(kinds.split_terminator(','), minutes, unsigned(ceiling)?, unsigned(free)?)
        .filter(|tests| tests_allowed != Some(true) || !tests.kinds.is_empty())
        .ok_or(StoreError::InvalidRecord)?;
    let sharing = sharing.map(|key| Sharing::parse(&key).ok_or(StoreError::InvalidRecord)).transpose()?;
    Ok(Choices { joined, tests_allowed, tests, sharing, used_day, used_ms: unsigned(used)? })
}

/// Read, change and write in one transaction, also against another copy of the
/// application. Refuses a sharing choice other than none without membership.
pub fn change<E: From<StoreError>>(path: &Path, change: impl FnOnce(&mut Choices) -> Result<(), E>) -> Result<(), E> {
    transact(path, read, change)
}

/// Switch tests off. The way out for the person when the row cannot be read:
/// the choices about tests are then reset, and the rest stays where readable.
pub fn refuse(path: &Path) -> Result<(), StoreError> {
    transact(path, |conn| match read(conn) {
        Err(StoreError::InvalidRecord) => salvage(conn),
        choices => choices,
    }, |choices| { choices.tests_allowed = Some(false); Ok(()) })
}

fn salvage(conn: &Connection) -> Result<Choices, StoreError> {
    Ok(conn.query_row("SELECT joined,sharing,used_day,used_ms FROM choices", [], |r| {
        let joined = yes_or_no(r, 0).unwrap_or_default();
        let sharing: Option<String> = r.get(1).unwrap_or_default();
        Ok(Choices { joined, sharing: sharing.and_then(|key| Sharing::parse(&key))
                .filter(|sharing| joined == Some(true) || *sharing == Sharing::None),
            used_day: r.get(2).unwrap_or_default(),
            used_ms: r.get(3).ok().and_then(|used: i64| used.try_into().ok()).unwrap_or_default(),
            ..Choices::default() })
    })?)
}

fn transact<E: From<StoreError>>(path: &Path, read: impl FnOnce(&Connection) -> Result<Choices, StoreError>,
    change: impl FnOnce(&mut Choices) -> Result<(), E>) -> Result<(), E> {
    let mut conn = crate::open_private(path)?;
    initialize(&mut conn, APP_ID, &[SCHEMA])?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(StoreError::from)?;
    let mut choices = read(&tx)?;
    change(&mut choices)?;
    write(&tx, &choices)?;
    Ok(tx.commit().map_err(StoreError::from)?)
}

fn write(conn: &Connection, choices: &Choices) -> Result<(), StoreError> {
    let signed = |value| i64::try_from(value).map_err(|_| StoreError::InvalidRecord);
    let kinds: Vec<_> = choices.tests.kinds.iter().filter_map(|k| workload_id(*k)).collect();
    conn.execute("INSERT OR REPLACE INTO choices VALUES(1,?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![choices.joined, choices.tests_allowed, kinds.join(","), choices.tests.minutes_per_day,
            signed(choices.tests.memory_ceiling_bytes)?, signed(choices.tests.memory_free_bytes)?,
            choices.sharing.map(Sharing::key), choices.used_day, signed(choices.used_ms)?])?;
    Ok(())
}

/// Before a test of at most `upper_ms`: the person still allows it and the day
/// has room for it. It is charged in full, so that a crash gives no time back.
pub fn charge(path: &Path, granted: &Tests, day: i64, used_ms: u64, upper_ms: u64) -> Result<(), Halt> {
    change(path, |choices| {
        if choices.tests_allowed != Some(true) || !choices.tests.covers(granted) { return Err(Halt::Changed); }
        let used_ms = used_ms + upper_ms;
        if used_ms > choices.tests.day_ms() { return Err(Halt::NoTime); }
        (choices.used_day, choices.used_ms) = (day, used_ms);
        Ok(())
    })
}

/// After it: the time that was really used.
pub fn settle(path: &Path, day: i64, used_ms: u64) -> Result<(), StoreError> {
    change(path, |choices| {
        (choices.used_day, choices.used_ms) = (day, used_ms);
        Ok(())
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use rusqlite::Connection;
    use std::path::PathBuf;

    pub(crate) struct Dir(pub(crate) PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }
    impl Dir {
        pub(crate) fn new() -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().canonicalize().unwrap().join(format!("autoference-rc-{}-{}",
                std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    pub(crate) fn save(path: &Path, choices: &Choices) -> Result<(), StoreError> {
        change(path, |stored| { *stored = choices.clone(); Ok(()) })
    }

    fn chosen() -> Choices {
        Choices { used_day: 20_000, used_ms: 5, joined: Some(true), tests_allowed: Some(true), sharing: Some(Sharing::Automatic),
            tests: Tests::new(["memory-access", "cpu-integer"].into_iter(), 7, 1 << 30, 9 << 30).unwrap() }
    }

    #[test]
    fn nothing_is_chosen_until_it_is_saved_and_reading_creates_no_file() {
        let dir = Dir::new();
        let path = dir.0.join("config/choices.sqlite3");
        let unset = load(&path).unwrap();
        assert_eq!((unset.joined, unset.tests_allowed, unset.sharing), (None, None, None));
        assert!(unset.tests.kinds.is_empty() && !dir.0.join("config").exists());
        // The limits that are shown are ones the person could choose.
        let shown = &unset.tests;
        assert!(Tests::new([].into_iter(), shown.minutes_per_day, shown.memory_ceiling_bytes,
            shown.memory_free_bytes).is_some());
        save(&path, &chosen()).unwrap();
        assert_eq!(load(&path).unwrap(), chosen());
        #[cfg(unix)]
        for entry in [&*path, path.parent().unwrap()] {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(entry.metadata().unwrap().permissions().mode() & 0o077, 0);
        }
    }

    #[test]
    fn sharing_needs_membership_and_a_refused_choice_changes_nothing() {
        let dir = Dir::new();
        let path = dir.0.join("choices.sqlite3");
        save(&path, &chosen()).unwrap();
        for joined in [None, Some(false)] {
            for sharing in [Sharing::EachTime, Sharing::Automatic] {
                assert!(save(&path, &Choices { joined, sharing: Some(sharing), ..chosen() }).is_err());
            }
        }
        assert_eq!(load(&path).unwrap(), chosen());
        save(&path, &Choices { joined: None, sharing: Some(Sharing::None), ..chosen() }).unwrap();
    }

    #[test]
    fn limits_out_of_range_and_unknown_or_repeated_kinds_are_refused() {
        let new = |kinds: &[&str], minutes, ceiling, free|
            Tests::new(kinds.iter().copied(), minutes, ceiling, free).is_some();
        let (ceiling, free) = (64 << 20, 8 << 30);
        assert!(new(&["cpu-integer"], 1, ceiling, free) && new(&["cpu-integer"], 1440, 16 << 30, 1 << 40));
        assert!(!new(&["inference-v6"], 1, ceiling, free) && !new(&["cpu-integer", "cpu-integer"], 1, ceiling, free));
        assert!(!new(&[], 0, ceiling, free) && !new(&[], 1441, ceiling, free));
        assert!(!new(&[], 1, ceiling - 1, free) && !new(&[], 1, (16 << 30) + 1, free));
        assert!(!new(&[], 1, ceiling, free - 1) && !new(&[], 1, ceiling, (1 << 40) + 1));
    }

    #[test]
    fn unknown_or_damaged_content_is_never_read_as_a_choice() {
        for damage in ["UPDATE choices SET kinds='unknown'", "UPDATE choices SET kinds=''",
            "UPDATE choices SET minutes_per_day=0", "UPDATE choices SET memory_ceiling_bytes=-1",
            "UPDATE choices SET memory_free_bytes=1", "PRAGMA user_version=2", "PRAGMA application_id=1",
            "CREATE TABLE unrelated(value)"] {
            let dir = Dir::new();
            let path = dir.0.join("choices.sqlite3");
            save(&path, &chosen()).unwrap();
            Connection::open(&path).unwrap().execute_batch(damage).unwrap();
            assert!(load(&path).is_err(), "{damage}");
        }
        let dir = Dir::new();
        let path = dir.0.join("choices.sqlite3");
        std::fs::write(&path, b"not a database, but long enough to look at").unwrap();
        assert!(load(&path).is_err() && save(&path, &chosen()).is_err());
    }

    #[test]
    fn a_test_is_charged_in_full_only_while_it_is_allowed_and_fits_the_day() {
        let dir = Dir::new();
        let path = dir.0.join("choices.sqlite3");
        let granted = chosen().tests;
        let charge = |used_ms, upper_ms| charge(&path, &granted, 20_001, used_ms, upper_ms);
        assert_eq!(charge(0, 1), Err(Halt::Changed), "nothing was ever allowed");
        save(&path, &chosen()).unwrap();
        assert_eq!(charge(1, 419_999), Ok(()));
        let stored = load(&path).unwrap();
        assert_eq!((stored.used_on(20_001), stored.used_on(20_000), stored.used_on(20_002)), (420_000, 0, 0));
        assert_eq!(charge(1, 420_000), Err(Halt::NoTime));
        settle(&path, 20_001, 7).unwrap();
        assert_eq!(load(&path).unwrap(), Choices { used_day: 20_001, used_ms: 7, ..chosen() });
        let tests = |kinds: &[&str], minutes, ceiling, free|
            Tests::new(kinds.iter().copied(), minutes, ceiling, free).unwrap();
        let both = ["memory-access", "cpu-integer"];
        for (tests, expected) in [(tests(&both, 8, 2 << 30, 8 << 30), Ok(())),
            (tests(&both[..1], 7, 1 << 30, 9 << 30), Err(Halt::Changed)),
            (tests(&both, 7, (1 << 30) - 1, 9 << 30), Err(Halt::Changed)),
            (tests(&both, 7, 1 << 30, (9 << 30) + 1), Err(Halt::Changed)),
            (tests(&both, 1, 1 << 30, 9 << 30), Err(Halt::NoTime))] {
            save(&path, &Choices { tests, ..chosen() }).unwrap();
            assert_eq!(charge(60_000, 1), expected);
        }
        save(&path, &Choices { tests_allowed: Some(false), ..chosen() }).unwrap();
        assert_eq!(charge(0, 1), Err(Halt::Changed));
    }

    /// The files as a crash in the middle of a write of `path` leaves them.
    pub(crate) fn crash(path: &Path, crashed: &Path, write: &str) {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(&format!("BEGIN IMMEDIATE; {write}")).unwrap();
        conn.cache_flush().unwrap();
        for suffix in ["", "-journal"] {
            let name = |path: &Path| { let mut name = path.as_os_str().to_owned(); name.push(suffix); name };
            std::fs::copy(name(path), name(crashed)).unwrap();
        }
    }
}
