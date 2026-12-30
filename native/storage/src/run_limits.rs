//! What keeps a run short and cool on a computer that does not tell the
//! processor temperature (decided by the owner on 24 December 2026): mains
//! power only, two minutes a run, then at least as much rest, and thirty
//! minutes in all. The numbers are a first proposal, not a measured safe value.
//!
//! The record lies in the private folder, so a restart or a second copy of the
//! application does not start afresh. It is written before the run as if the
//! run takes its full time: a run that is cut off counts in full.
//!
//! Every time counts from the start of the computer, not from the clock, which
//! anyone can set. After a restart only the time since then counts as rest.
//!
//! The private folder must stay one fixed place per person where these limits
//! apply: a choice of folder would start the count afresh.
use serde_json::{json, Value};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const RUN: Duration = Duration::from_secs(2 * 60);
/// All runs together. The count starts again after as long without a run.
pub const TOTAL: Duration = Duration::from_secs(30 * 60);
pub const LEAST_REST: Duration = Duration::from_secs(30);
pub const RECORD_FILE: &str = "run-limits-v1.json";
pub(crate) const LOOK: Duration = Duration::from_millis(200);

pub const RESTING: &str = "reference_resting";
pub const TOTAL_USED: &str = "reference_total_used";
pub const NOT_ON_MAINS: &str = "reference_not_on_mains";
pub const RUN_ENDED: &str = "reference_two_minutes";

/// The rest that must follow a run.
pub fn rest_after(run: Duration) -> Duration { run.max(LEAST_REST) }

/// Durations; `ended` counts from the start of the computer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Record { ended: Duration, run: Duration, total: Duration }

impl Record {
    fn parse(text: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(text).ok()?;
        let read = |name: &str| value.get(name)?.as_u64().map(Duration::from_millis);
        Some(Self { ended: read("ended_ms")?, run: read("run_ms")?, total: read("total_ms")? })
    }

    fn write(self, path: &Path) -> std::io::Result<()> {
        let millis = |time: Duration| u64::try_from(time.as_millis()).unwrap_or(u64::MAX);
        let mut file = std::fs::File::create(path)?;
        write!(file, "{}", json!({"ended_ms": millis(self.ended), "run_ms": millis(self.run), "total_ms": millis(self.total)}))?;
        file.sync_all()
    }

    /// The rest since the run; `None` while a run that was cut off could still take.
    fn idle(self, now: Duration) -> Option<Duration> {
        match now.checked_sub(self.ended) {
            None if now + self.run < self.ended => Some(now), // the computer restarted
            idle => idle,
        }
    }

    /// The time already used, when the next run may start now.
    fn next(self, now: Duration) -> Result<Duration, &'static str> {
        let idle = self.idle(now).ok_or(RESTING)?;
        if idle < rest_after(self.run) { return Err(RESTING); }
        if idle >= TOTAL { return Ok(Duration::ZERO); }
        if self.total.saturating_add(RUN) > TOTAL { return Err(TOTAL_USED); }
        Ok(self.total)
    }
}

/// One admitted run. Without `end` it stays recorded as a full one.
#[must_use]
#[derive(Debug)]
pub struct Turn { path: PathBuf, started: Duration, before: Duration }

impl Turn {
    /// `now` is the time since the computer started. The caller holds the lock on one run at a time.
    pub fn begin(folder: &Path, now: Duration) -> Result<Self, &'static str> {
        const UNKNOWN: &str = "reference_journal_unavailable";
        let path = folder.join(RECORD_FILE);
        let mut text = String::new();
        let before = match std::fs::File::open(&path).and_then(|file| file.take(512).read_to_string(&mut text)) {
            Err(error) if error.kind() == ErrorKind::NotFound => Duration::ZERO,
            Err(error) if error.kind() != ErrorKind::InvalidData => return Err(UNKNOWN),
            _ => {
                // Damaged: the longest rest counts from now.
                let Some(record) = Record::parse(&text) else {
                    Record { ended: now, run: RUN, total: TOTAL }.write(&path).map_err(|_| UNKNOWN)?;
                    return Err(TOTAL_USED);
                };
                record.next(now)?
            }
        };
        Record { ended: now + RUN, run: RUN, total: before + RUN }.write(&path).map_err(|_| UNKNOWN)?;
        Ok(Self { path, started: now, before })
    }

    /// The run is over and everything it started has stopped.
    pub fn end(self, now: Duration) {
        // A failed write leaves the full run recorded.
        let Some(run) = now.checked_sub(self.started) else { return };
        // The computer may have slept for hours in between.
        let run = run.min(TOTAL);
        let _ = Record { ended: now, run, total: self.before.saturating_add(run) }.write(&self.path);
    }
}

/// How long a comparison may take from now, with its rests, before the total
/// ends it: a run is followed by at least as much rest.
pub fn comparison_time(folder: &Path, now: Duration) -> Duration {
    let text = std::fs::read_to_string(folder.join(RECORD_FILE)).unwrap_or_default();
    let used = Record::parse(&text).filter(|record| record.idle(now).is_none_or(|idle| idle < TOTAL)).map_or(Duration::ZERO, |record| record.total);
    // The last run must be able to take its full time.
    2 * TOTAL.saturating_sub(RUN).saturating_sub(used)
}

/// What must hold during the whole run. `None` is unknown, and unknown stops it.
#[derive(Clone, Copy, Debug)]
pub struct Reading { pub on_mains: Option<bool>, pub memory_left: Option<bool> }

pub fn allowed(reading: Reading) -> Result<(), &'static str> {
    if reading.on_mains != Some(true) { return Err(NOT_ON_MAINS); }
    if reading.memory_left != Some(true) { return Err("reference_memory_insufficient"); }
    Ok(())
}

/// Look until `done`. The first broken limit is the answer, and from then on
/// `stop` is called at every look, so nothing that starts late is missed.
/// It runs beside the measurement and needs no answer from it.
pub fn watch(
    deadline: Instant,
    cancel: &AtomicBool,
    done: &AtomicBool,
    now: impl Fn() -> Instant,
    read: impl Fn() -> Reading,
    stop: impl Fn(),
) -> Option<&'static str> {
    let mut broken = None;
    while !done.load(Ordering::Acquire) {
        broken = broken.or_else(|| {
            if cancel.load(Ordering::Acquire) { return Some("reference_cancelled"); }
            if now() >= deadline { return Some("reference_deadline"); }
            // There was room at the start, so other programs took it.
            allowed(read()).err().map(|reason| if reason == "reference_memory_insufficient" { "reference_computer_busy" } else { reason })
        });
        if broken.is_some() { stop(); }
        std::thread::sleep(LOOK);
    }
    broken
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Duration = Duration::from_secs(1_000_000);
    const SECOND: Duration = Duration::from_secs(1);

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("autoference-limits-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_comparison_gets_what_is_left_of_the_total_with_its_rests() {
        let folder = folder("comparison");
        assert_eq!(comparison_time(&folder, START), 2 * (TOTAL - RUN));
        let record = Record { ended: START, run: SECOND, total: 10 * 60 * SECOND };
        record.write(&folder.join(RECORD_FILE)).unwrap();
        assert_eq!(comparison_time(&folder, START + SECOND), 36 * 60 * SECOND);
        assert_eq!(comparison_time(&folder, START + TOTAL), 2 * (TOTAL - RUN));
        assert_eq!(comparison_time(&folder, TOTAL), 2 * (TOTAL - RUN)); // restarted
        Record { total: TOTAL, ..record }.write(&folder.join(RECORD_FILE)).unwrap();
        assert_eq!(comparison_time(&folder, START + SECOND), Duration::ZERO);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_run_is_followed_by_as_much_rest_and_at_least_the_least() {
        let folder = folder("rest");
        for (run, rest) in [(100 * SECOND, 100 * SECOND), (SECOND, LEAST_REST)] {
            let _ = std::fs::remove_file(folder.join(RECORD_FILE));
            Turn::begin(&folder, START).unwrap().end(START + run);
            assert_eq!(Turn::begin(&folder, START + run + rest - SECOND).unwrap_err(), RESTING);
            Turn::begin(&folder, START + run + rest).unwrap().end(START + run + rest);
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn all_runs_together_stay_within_the_total_until_as_long_without_one() {
        let folder = folder("total");
        let (mut now, mut used) = (START, Duration::ZERO);
        let refused = loop {
            match Turn::begin(&folder, now) {
                Ok(turn) => { turn.end(now + RUN); used += RUN; now += 2 * RUN; }
                Err(reason) => break reason,
            }
        };
        assert_eq!((refused, used), (TOTAL_USED, TOTAL));
        let ended = now - RUN;
        assert_eq!(Turn::begin(&folder, ended + TOTAL - SECOND).unwrap_err(), TOTAL_USED);
        assert!(Turn::begin(&folder, ended + TOTAL).is_ok());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_run_that_was_cut_off_counts_in_full() {
        let folder = folder("cut");
        drop(Turn::begin(&folder, START).unwrap());
        assert_eq!(Turn::begin(&folder, START + SECOND).unwrap_err(), RESTING);
        assert_eq!(Turn::begin(&folder, START + 2 * RUN - SECOND).unwrap_err(), RESTING);
        assert_eq!(Turn::begin(&folder, START + 2 * RUN).unwrap().before, RUN);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_damaged_record_waits_and_then_recovers() {
        let folder = folder("damaged");
        for write in [&(|path: &Path| std::fs::write(path, "")) as &dyn Fn(&Path) -> std::io::Result<()>,
            &|path| std::fs::write(path, [0xff; 9])] {
            write(&folder.join(RECORD_FILE)).unwrap();
            assert_eq!(Turn::begin(&folder, START).unwrap_err(), TOTAL_USED);
            assert_eq!(Turn::begin(&folder, START + TOTAL - SECOND).unwrap_err(), TOTAL_USED);
            assert!(Turn::begin(&folder, START + TOTAL).is_ok());
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_sleep_during_a_run_costs_no_more_than_the_longest_rest() {
        let folder = folder("sleep");
        Turn::begin(&folder, START).unwrap().end(START + 10 * TOTAL);
        assert_eq!(Turn::begin(&folder, START + 11 * TOTAL - SECOND).unwrap_err(), RESTING);
        assert!(Turn::begin(&folder, START + 11 * TOTAL).is_ok());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn after_a_restart_only_the_time_since_then_is_rest() {
        let folder = folder("restart");
        for (run, total, since, answer) in [
            (RUN, RUN, RUN - SECOND, Err(RESTING)), (RUN, RUN, RUN, Ok(RUN)),
            (RUN, TOTAL, TOTAL - SECOND, Err(TOTAL_USED)), (RUN, TOTAL, TOTAL, Ok(Duration::ZERO)),
        ] {
            Record { ended: START, run, total }.write(&folder.join(RECORD_FILE)).unwrap();
            assert_eq!(Turn::begin(&folder, since).map(|turn| turn.before), answer, "{since:?}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn unknown_or_absent_mains_power_and_memory_refuse() {
        let good = Reading { on_mains: Some(true), memory_left: Some(true) };
        assert_eq!(allowed(good), Ok(()));
        for on_mains in [None, Some(false)] { assert_eq!(allowed(Reading { on_mains, ..good }), Err(NOT_ON_MAINS)); }
        for memory_left in [None, Some(false)] {
            assert_eq!(allowed(Reading { memory_left, ..good }), Err("reference_memory_insufficient"));
        }
    }

    #[test]
    fn the_watch_names_the_first_broken_limit_and_keeps_stopping() {
        let (cancel, done, stops) = (AtomicBool::new(false), AtomicBool::new(false), std::cell::Cell::new(0));
        let looks = std::cell::Cell::new(0);
        let start = Instant::now();
        // Power is lost at the third look and comes back; the time is up at the fourth.
        let broken = watch(start + RUN, &cancel, &done,
            || start + if looks.get() >= 3 { RUN } else { Duration::ZERO },
            || { looks.set(looks.get() + 1); Reading { on_mains: Some(looks.get() != 3), memory_left: Some(true) } },
            || { stops.set(stops.get() + 1); if stops.get() == 2 { done.store(true, Ordering::Release) } });
        assert_eq!((broken, stops.get(), looks.get()), (Some(NOT_ON_MAINS), 2, 3));
        let done = AtomicBool::new(false);
        assert_eq!(watch(start + RUN, &cancel, &done, || start, || Reading { on_mains: Some(true), memory_left: Some(false) },
            || done.store(true, Ordering::Release)), Some("reference_computer_busy"));
    }
}
