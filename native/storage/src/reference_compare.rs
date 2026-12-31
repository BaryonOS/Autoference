//! Compare the thread settings of one model by repeating the supervised
//! reference run (`reference_run`). One time limit covers the whole
//! comparison. A run stopped because other programs needed the memory or the
//! disk is repeated until they are done, and the result says how often. A run stopped
//! by a warm processor is repeated after a pause (`cooled`). Any other
//! refusal ends the comparison without a verdict, except on the graphics
//! card: a card that cannot be used is left out, and the result says so. A
//! comparison that cannot finish in time stops as soon as its runs show that.
use autoference_core::supervision::LAUNCHER_CEILING;
use autoference_core::thread_settings::{self, Threads, Times, Verdict};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub const SCHEMA: &str = "essential-settings-comparison-v1";
/// What a graphics card, its driver or AI software without support for it can
/// cause. Anything else says nothing about the card.
const CARD_REFUSALS: [&str; 7] = ["reference_card_unusable", "reference_estimate_unavailable", "reference_memory_insufficient",
    "reference_budget_invalid", "reference_runtime_not_ready", "reference_measurement_failed", "runtime-unmapped-library"];
const BUSY: &str = "reference_computer_busy";
/// What keeps a computer busy often ends within seconds, but the pressure that
/// the kernel reports is an average that needs half a minute to fall again.
const PAUSE: Duration = Duration::from_secs(5);
/// How long one run may wait for other programs. A computer that stays busy, or a
/// model that causes the pressure itself, must not use up a limit of hours.
const PATIENCE: Duration = Duration::from_secs(600);

/// shortcut: one fixed share of all processors, until measured what other work changes a verdict.
const BUSY_PERMILLE: u16 = 100;

/// All processor time and the unused part of it, from the text of `/proc/stat`.
#[cfg(any(not(windows), test))]
fn stat(text: &str) -> Option<(u64, u64)> {
    let mut fields = text.lines().next()?.strip_prefix("cpu ")?.split_whitespace();
    // Guest time is already counted in the first eight fields.
    let mut times = [0u64; 8];
    for time in &mut times { *time = fields.next()?.parse().ok()?; }
    let total = times.iter().copied().try_fold(0u64, u64::checked_add)?;
    // Waiting for a disk (the fifth) leaves the processor free.
    Some((total, times[3].checked_add(times[4])?))
}

fn busy(before: Option<(u64, u64)>, after: Option<(u64, u64)>) -> Result<bool, &'static str> {
    use autoference_core::hardware::cpu_reserve::load_above_v1;
    before.zip(after).and_then(|(a, b)| load_above_v1(a, b, BUSY_PERMILLE))
        .ok_or("reference_sensor_missing")
}

/// Treat unknown load as busy. Use `checked_others_busy` to distinguish a missing reading.
pub fn others_busy() -> bool {
    checked_others_busy().unwrap_or(true)
}

/// Sample between runs, when no model runs. Missing load cannot establish a quiet comparison.
pub fn checked_others_busy() -> Result<bool, &'static str> {
    checked_others_busy_with(sleep)
}

fn sleep(duration: Duration) -> Result<(), &'static str> {
    std::thread::sleep(duration);
    Ok(())
}

/// Wait for a complete sample interval or return the interruption without a reading.
pub fn checked_others_busy_with(wait: impl FnOnce(Duration) -> Result<(), &'static str>) -> Result<bool, &'static str> {
    #[cfg(not(windows))]
    let read = || stat(&std::fs::read_to_string("/proc/stat").ok()?);
    #[cfg(windows)]
    let read = || autoference_windows_fs::readings::processor_times().map(|times| (times.all, times.free));
    let before = read();
    wait(Duration::from_millis(500))?;
    busy(before, read())
}

/// Out of time inside a run shows up as whatever the run was doing then.
pub fn named(reason: &'static str, end: Instant) -> &'static str {
    named_at(reason, end, Instant::now())
}

fn named_at(reason: &'static str, end: Instant, now: Instant) -> &'static str {
    if now < end || ["reference_cancelled", "reference_teardown_failed"].contains(&reason) { reason } else { "reference_deadline" }
}

/// Check the reply after supervision, including the last successful run.
pub fn within_limit<T>(result: Result<T, &'static str>, end: Instant) -> Result<T, &'static str> {
    within_limit_at(result, end, Instant::now())
}

fn within_limit_at<T>(result: Result<T, &'static str>, end: Instant, now: Instant) -> Result<T, &'static str> {
    match result {
        Ok(_) if now >= end => Err("reference_deadline"),
        Err(reason) => Err(named_at(reason, end, now)),
        value => value,
    }
}

fn comparison_reply(result: Result<Value, &'static str>, on_card: bool, run_end: Instant, end: Instant, now: Instant)
    -> Result<Value, &'static str>
{
    // A refused optional card contributes no measurement. Keep CPU work only
    // while the whole comparison still has time.
    if now >= end || (on_card && result.as_ref().is_err_and(|reason| CARD_REFUSALS.contains(reason))) {
        return within_limit_at(result, end, now);
    }
    match within_limit_at(result, run_end, now) {
        Err("reference_deadline") if run_end < end => Err("reference_run_too_long"),
        result => result,
    }
}

/// Warm from the run before, a processor is often cool enough again within a minute.
const COOL: Duration = Duration::from_secs(30);
const COOL_DOWNS: usize = 2;

/// A computer without a temperature reading rests between the runs, two minutes
/// at most (`run_limits`). The supervisor knows when that is over.
const REST: Duration = Duration::from_secs(5);
const RESTS: usize = 30;

/// Repeats `run` after the processor cooled down or rested, instead of losing the whole
/// comparison. The heat limits themselves stay with every run. `wait` returns
/// false when the time is up; it returns early after a cancel, which the next run then reports.
pub fn cooled<T>(run: impl FnMut() -> Result<T, &'static str>, mut wait: impl FnMut(Duration) -> bool) -> Result<T, &'static str> {
    cooled_interruptible(run, |pause| Ok(wait(pause)))
}

/// Propagate an interrupted cooling or rest period without starting another run.
pub fn cooled_interruptible<T>(
    mut run: impl FnMut() -> Result<T, &'static str>,
    mut wait: impl FnMut(Duration) -> Result<bool, &'static str>,
) -> Result<T, &'static str> {
    let (mut warm, mut rests) = (0, 0);
    loop {
        match run() {
            Err("reference_too_warm") if warm < COOL_DOWNS && wait(COOL)? => warm += 1,
            Err("reference_resting") if rests < RESTS => if wait(REST)? { rests += 1 } else { return Err("reference_deadline") },
            result => return result,
        }
    }
}

/// `measure(setting, on the card, time left)` is one supervised run. With
/// `card` the standard threads also run on the graphics card, as the last row; `progress` receives
/// the finished and planned runs. The planned number is known after the
/// first run, which says how many settings this computer has.
pub fn compare(
    limit: Duration,
    card: bool,
    measure: impl FnMut(usize, bool, Duration) -> Result<Value, &'static str>,
    progress: impl FnMut(usize, usize),
) -> Result<Value, &'static str> {
    compare_interruptible(limit, card, measure, progress, sleep)
}

/// As `compare`, with a wait that can interrupt a busy retry before another run.
pub fn compare_interruptible(
    limit: Duration,
    card: bool,
    measure: impl FnMut(usize, bool, Duration) -> Result<Value, &'static str>,
    progress: impl FnMut(usize, usize),
    wait: impl FnMut(Duration) -> Result<(), &'static str>,
) -> Result<Value, &'static str> {
    compare_with_clock(limit, card, measure, progress, wait, Instant::now)
}

fn compare_with_clock(
    limit: Duration,
    card: bool,
    mut measure: impl FnMut(usize, bool, Duration) -> Result<Value, &'static str>,
    mut progress: impl FnMut(usize, usize),
    mut wait: impl FnMut(Duration) -> Result<(), &'static str>,
    now: impl Fn() -> Instant,
) -> Result<Value, &'static str> {
    const FAILED: &str = "reference_supervisor_failed";
    let end = now() + limit;
    let (mut repeated, waited) = (0, std::cell::Cell::new(Duration::ZERO));
    let mut run = |setting, on_card| {
        let mut held_up = None;
        // Time that other programs took is not a limit that was chosen too short.
        let blame = |reason, held_up: Option<Instant>| {
            if reason == "reference_deadline" && (held_up.is_some() || waited.get() * 2 > limit) { BUSY } else { reason }
        };
        loop {
            let start = now();
            let run_end = end.min(start + LAUNCHER_CEILING);
            let left = run_end.saturating_duration_since(start);
            if left.is_zero() {
                return Err(blame("reference_deadline", held_up));
            }
            let reply = measure(setting, on_card, left);
            let finished = now();
            match comparison_reply(reply, on_card, run_end, end, finished) {
                Err(BUSY) if held_up.is_none_or(|since| finished.duration_since(since) < PATIENCE) => {
                    held_up = held_up.or(Some(finished));
                    repeated += 1;
                    wait(PAUSE.min(end.saturating_duration_since(now()))).map_err(|reason| blame(reason, held_up))?;
                    waited.set(waited.get() + now().duration_since(start));
                }
                result => return Ok((result.map_err(|reason| blame(reason, held_up))?, finished.duration_since(start))),
            }
        }
    };
    let (first, _) = run(0, false)?;
    let mut fastest = Duration::MAX;
    let mut threads = expected_settings(&first["threads"], card).ok_or(FAILED)?;
    let rows = threads.len();
    let settings = rows - usize::from(card);
    // Supervised steps include both counts, even when the selected setting uses
    // only physical cores. Older standalone results expose just the selected pair.
    if first["settings"].as_u64() != Some(settings as u64)
        || first.get("standard_threads").is_some_and(|pair| pair != &first["threads"])
    {
        return Err("reference_changed");
    }
    let mut refused = (!card).then_some("reference_card_unusable");
    let same = |value: &Value| ["model_sha256", "runtime_identity", "placement", "settings", "context", "standard_threads"].iter()
        .all(|key| value[*key] == first[*key]);
    let mut rounds = vec![vec![None; rows]; thread_settings::ROUNDS];
    let (mut done, mut done_on_card, mut busy) = (0, 0, false);
    for (round, times) in rounds.iter_mut().enumerate() {
        for setting in thread_settings::order(rows, round) {
            let on_card = setting == settings;
            if on_card && refused.is_some() {
                continue;
            }
            let value = if done == 0 { first.clone() } else {
                match run(if on_card { 0 } else { setting }, on_card) {
                    Err(reason) if on_card && CARD_REFUSALS.contains(&reason) => {
                        refused = Some(reason);
                        // Not planned again; the runs it had are done.
                        progress(done, settings * thread_settings::ROUNDS + done_on_card);
                        continue;
                    }
                    result => {
                        let (value, took) = result?;
                        // Without the pauses to cool down, which `took` includes.
                        let took = value["took"].as_f64().and_then(|n| Duration::try_from_secs_f64(n).ok()).map_or(took, |own| own.min(took));
                        if !on_card { fastest = fastest.min(took); }
                        value
                    }
                }
            };
            // Check even the first observation of each alternative against the original plan.
            let expected = threads[setting];
            if !same(&value) || (value["card"] == true) != on_card
                || value["threads"] != json!([expected.generation, expected.prompt])
            {
                return Err("reference_changed");
            }
            times[setting] = Some(Times::from_manifest(&value["measurement"]).ok_or(FAILED)?);
            busy |= value["busy"] == true;
            done += 1;
            done_on_card += usize::from(on_card);
            let left = if refused.is_some() { done_on_card } else { thread_settings::ROUNDS };
            progress(done, settings * thread_settings::ROUNDS + left);
            // The least time the runs on the processor still need. The first run tells
            // nothing, as it also reads the model from disk, and a setting not measured yet may be faster.
            let measured = done - done_on_card;
            let pace = if measured < settings { fastest / 2 } else { fastest };
            let runs = u32::try_from(settings * thread_settings::ROUNDS - measured).map_err(|_| FAILED)?;
            let left = end.saturating_duration_since(now());
            if measured > 1 && pace * runs > left {
                return Err(if pace * runs > left + waited.get() { "reference_too_slow" } else { BUSY });
            }
        }
    }
    if refused.is_some() {
        threads.truncate(settings);
        rounds.iter_mut().for_each(|times| times.truncate(settings));
    }
    let better = decision(threads.len(), &rounds).ok_or(FAILED)?;
    let listed: Vec<_> = threads.iter().enumerate().map(|(setting, used)| json!({
        "threads": [used.generation, used.prompt], "card": used.card,
        "seconds": rounds.iter().map(|round| round[setting].map(|t| [t.cold, t.warm])).collect::<Vec<_>>(),
    })).collect();
    Ok(json!({"schema": SCHEMA, "model_sha256": first["model_sha256"], "runtime_identity": first["runtime_identity"],
        "placement": first["placement"], "context": first["context"], "settings": listed, "better": better, "card_refused": refused,
        "repeated": repeated, "busy": busy}))
}

pub(crate) fn decision(settings: usize, rounds: &[Vec<Option<Times>>]) -> Option<Value> {
    match thread_settings::verdict(settings, rounds) {
        Verdict::Unfinished => None,
        Verdict::KeepStandard => Some(Value::Null),
        Verdict::Better { setting, least_saving } => Some(json!({"setting": setting, "least_saving": least_saving})),
    }
}

pub(crate) struct Replay {
    pub better: Value,
    settings: Vec<Threads>,
    rounds: Vec<Vec<Option<Times>>>,
}

impl Replay {
    fn winner_index(&self) -> Option<usize> {
        usize::try_from(self.better["setting"].as_u64()?).ok().filter(|&i| i < self.settings.len())
    }

    pub fn winner(&self) -> Option<Threads> {
        self.winner_index().map(|index| self.settings[index])
    }

    /// The first row used the entire processor budget after the desktop reserve.
    pub fn matches_budget(&self, budget: Option<(u32, u32)>) -> bool {
        self.settings.first().is_some_and(|standard| budget == Some((standard.generation, standard.prompt)))
    }

    /// The standard may be slower than a previously saved setting. Compare
    /// the two in the same rounds, including the repeated-question limit.
    pub fn saving_against(&self, current: Threads) -> Option<f64> {
        let old = self.settings.iter().position(|&s| s == current)?;
        thread_settings::least_saving(&self.rounds, self.winner_index()?, old)
    }
}

fn expected_settings(standard: &Value, card: bool) -> Option<Vec<Threads>> {
    let count = |i: usize| standard[i].as_u64().filter(|n| (1..=65536).contains(n)).map(|n| n as u32);
    let (physical, all) = (count(0)?, count(1)?);
    if physical > all { return None; }
    let mut expected = thread_settings::candidates(physical, all);
    if card {
        expected.push(Threads { card: true, ..*expected.first()? });
    }
    Some(expected)
}

// Reproduce the decision from the recorded times. This does not requalify the hardware.
pub(crate) fn replay(value: &Value, model: &str, runtime: &str) -> Option<Replay> {
    use autoference_core::{runtime::CONTEXTS, thread_settings::ROUNDS};
    let context = u32::try_from(value["context"].as_u64()?).ok()?;
    if value["schema"] != SCHEMA || !CONTEXTS.contains(&context)
        || value["model_sha256"] != model || value["runtime_identity"] != runtime
        || ![model, runtime].iter().all(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    { return None; }
    let rows = value["settings"].as_array()?;
    if value["recalled"] == true {
        return (rows.is_empty() && value.get("better")?.is_null()).then(|| Replay { better: Value::Null, settings: vec![], rounds: vec![] });
    }
    let expected = expected_settings(&rows.first()?["threads"], rows.last()?["card"] == true)?;
    if rows.len() != expected.len() { return None; }
    let mut rounds = vec![Vec::new(); ROUNDS];
    for (row, setting) in rows.iter().zip(&expected) {
        // Early CPU-only comparisons did not record a card flag.
        if row["threads"] != json!([setting.generation, setting.prompt])
            || row.get("card").map_or(Some(false), Value::as_bool)? != setting.card
        { return None; }
        let seconds = row["seconds"].as_array().filter(|r| r.len() == ROUNDS)?;
        for (round, pair) in rounds.iter_mut().zip(seconds) {
            let pair = pair.as_array().filter(|p| p.len() == 2)?;
            let time = |i: usize| pair[i].as_f64().filter(|v| v.is_finite() && *v > 0.0);
            round.push(Some(Times { cold: time(0)?, warm: time(1)? }));
        }
    }
    let better = decision(rows.len(), &rounds)?;
    let saved = value.get("better")?;
    if saved.is_null() != better.is_null() || saved["setting"] != better["setting"] { return None; }
    Some(Replay { better, settings: expected, rounds })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measured(setting: usize, seconds: f64) -> Value {
        let phase = json!({"metrics": {"wall": {"median": seconds}}});
        let threads = [[14, 28], [14, 14], [7, 28]][setting];
        json!({"model_sha256": "a", "runtime_identity": "b", "placement": "cpuset", "settings": 3, "context": 8192,
            "threads": threads,
            "measurement": {"results": {"cold": phase, "warm": phase}}})
    }

    #[test]
    fn every_setting_runs_three_times_and_the_faster_one_is_named() {
        let mut runs = Vec::new();
        let mut seen = Vec::new();
        let result = compare(Duration::from_secs(60), false, |setting, _, _| {
            runs.push(setting);
            Ok(measured(setting, [10.0, 8.0, 12.0][setting]))
        }, |done, planned| seen.push((done, planned))).unwrap();
        assert_eq!(runs, [0, 1, 2, 2, 1, 0, 0, 1, 2]);
        assert_eq!((seen[0], seen.len(), seen[8]), ((1, 9), 9, (9, 9)));
        assert_eq!((&result["better"]["setting"], &result["card_refused"]), (&json!(1), &json!("reference_card_unusable")));
        assert_eq!(result["settings"][1], json!({"threads": [14, 14], "card": false, "seconds": [[8.0, 8.0], [8.0, 8.0], [8.0, 8.0]]}));
    }

    #[test]
    fn the_first_observation_of_each_setting_must_fit_the_original_processors() {
        for (different, card) in [(1, false), (2, false), (0, true)] {
            let mut runs = 0;
            let result = compare(Duration::from_secs(60), card, |setting, on_card, _| {
                runs += 1;
                let mut value = measured(setting, 10.0);
                value["card"] = json!(on_card);
                if (setting, on_card) == (different, card) {
                    value["threads"] = json!([8, 16]);
                }
                Ok(value)
            }, |_, _| ());
            assert_eq!(result, Err("reference_changed"));
            assert_eq!(runs, if card { 4 } else { different + 1 });
        }
    }

    #[test]
    fn smaller_plans_round_trip_without_exposing_the_supervisor_field() {
        for plan in [vec![[1, 1]], vec![[4, 4], [2, 4]], vec![[1, 2], [1, 1]]] {
            let model = "a".repeat(64);
            let runtime = "b".repeat(64);
            let result = compare(Duration::from_secs(60), false, |setting, _, _| {
                let mut value = measured(setting, 10.0);
                value["model_sha256"] = json!(model);
                value["runtime_identity"] = json!(runtime);
                value["settings"] = json!(plan.len());
                value["standard_threads"] = json!(plan[0]);
                value["threads"] = json!(plan[setting]);
                Ok(value)
            }, |_, _| ()).unwrap();
            assert!(result.get("standard_threads").is_none());
            assert!(replay(&result, &model, &runtime).is_some());
        }
    }

    #[test]
    fn unchanged_selected_threads_cannot_hide_a_changed_processor_budget() {
        let mut runs = 0;
        let result = compare(Duration::from_secs(60), false, |setting, _, _| {
            runs += 1;
            let mut value = measured(setting, 10.0);
            // The physical-only setting is still [14, 14] after a logical CPU disappears.
            value["standard_threads"] = if setting == 1 { json!([14, 27]) } else { json!([14, 28]) };
            Ok(value)
        }, |_, _| ());
        assert_eq!(result, Err("reference_changed"));
        assert_eq!(runs, 2);
    }

    #[test]
    fn other_work_before_any_run_is_reported() {
        let _: fn() -> bool = others_busy;
        for (busy_run, busy) in [(0, false), (1, true), (9, true)] {
            let mut runs = 0;
            let result = compare(Duration::from_secs(60), false, |setting, _, _| {
                runs += 1;
                let mut value = measured(setting, 10.0);
                value["busy"] = json!(runs == busy_run);
                Ok(value)
            }, |_, _| ()).unwrap();
            assert_eq!(result["busy"], busy);
        }
        let text = |user: u64, idle: u64, wait: u64| format!("cpu  {user} 0 0 {idle} {wait} 0 0 0 0 0\ncpu0 1 1 1 1 1 1 1 1 0 0\n");
        assert_eq!(stat(&text(125, 150, 25)), Some((300, 175)));
        assert_eq!(busy(stat(&text(100, 100, 0)), stat(&text(125, 150, 25))), Ok(true));
        assert_eq!(busy(stat(&text(100, 100, 0)), stat(&text(110, 150, 40))), Ok(false));
        for after in [text(100, 100, 0), text(1, 1, 0), "cpu 1 2".into(), String::new()] {
            assert_eq!(busy(stat(&text(100, 100, 0)), stat(&after)), Err("reference_sensor_missing"), "{after}");
        }
    }
    #[test]
    fn inconsistent_cpu_samples_cannot_establish_a_quiet_interval() {
        for after in [(110, 39), (110, 51), (110, 111)] {
            assert_eq!(busy(Some((100, 40)), Some(after)), Err("reference_sensor_missing"));
        }
    }

    #[test]
    fn unknown_load_ends_the_comparison_even_on_the_optional_card() {
        for missing in [0, 3] {
            let mut calls = 0;
            let result = compare(Duration::from_secs(60), true, |setting, card, _| {
                let sample = Some((100, 40));
                let before = (calls != missing).then_some((90, 35));
                if calls == missing { assert_eq!(card, missing == 3); }
                busy(before, sample)?;
                calls += 1;
                Ok(measured(setting, 10.0))
            }, |_, _| ());
            assert_eq!(result, Err("reference_sensor_missing"));
            assert_eq!(calls, missing);
        }
    }

    #[test]
    fn aggregate_processor_time_cannot_wrap() {
        assert_eq!(stat(&format!("cpu  {} 1 0 0 0 0 0 0", u64::MAX)), None);
    }

    #[test]
    fn no_clear_difference_keeps_the_standard() {
        let result = compare(Duration::from_secs(60), false, |setting, _, _| Ok(measured(setting, 10.0)), |_, _| ()).unwrap();
        assert_eq!(result["better"], Value::Null);
    }

    #[test]
    fn cancellation_interrupts_the_sample_and_the_busy_retry() {
        let sample = checked_others_busy_with(|duration| {
            assert_eq!(duration, Duration::from_millis(500));
            Err("reference_cancelled")
        });
        assert_eq!(sample, Err("reference_cancelled"));

        let clock = std::cell::Cell::new(Instant::now());
        let mut runs = 0;
        let result = compare_with_clock(Duration::from_secs(3), false, |_, _, _| {
            runs += 1;
            clock.set(clock.get() + Duration::from_secs(1));
            Err("reference_computer_busy")
        }, |_, _| panic!("no progress"), |pause| {
            assert_eq!(pause, Duration::from_secs(2));
            Err("reference_cancelled")
        }, || clock.get());
        assert_eq!(result, Err("reference_cancelled"));
        assert_eq!(runs, 1);
    }

    #[test]
    fn a_busy_moment_repeats_that_run_a_few_times_and_is_reported() {
        let busy = |refusals: usize| {
            let mut runs = Vec::new();
            let result = compare_interruptible(Duration::from_secs(60), false, |setting, _, _| {
                runs.push(setting);
                if (2..2 + refusals).contains(&runs.len()) { Err("reference_computer_busy") } else { Ok(measured(setting, 10.0)) }
            }, |_, _| (), |pause| {
                assert_eq!(pause, Duration::from_secs(5));
                Ok(())
            });
            (result, runs)
        };
        let (result, runs) = busy(3);
        assert_eq!((result.unwrap()["repeated"].as_u64(), runs), (Some(3), vec![0, 1, 1, 1, 1, 2, 2, 1, 0, 0, 1, 2]));
        // More refusals than the pressure average needs to fall again.
        assert_eq!(busy(20).0.unwrap()["repeated"], 20);
    }

    #[test]
    fn waiting_for_other_programs_ends_and_is_named_as_such() {
        // `refused` says which runs are refused; every run takes `seconds`.
        let compare = |limit: u64, seconds: u64, refused: &dyn Fn(usize) -> bool| {
            let (start, runs) = (Instant::now(), std::cell::Cell::new(0));
            let clock = std::cell::Cell::new(start);
            let end = start + Duration::from_secs(limit);
            let result = compare_with_clock(Duration::from_secs(limit), false, |setting, _, _| {
                runs.set(runs.get() + 1);
                clock.set(clock.get() + Duration::from_secs(seconds));
                if refused(runs.get()) { Err(BUSY) } else { Ok(measured(setting, 10.0)) }
            }, |_, _| (), |pause| {
                clock.set(clock.get() + pause);
                within_limit_at(Ok(()), end, clock.get())
            }, || clock.get());
            (result.map(|value| value["repeated"].clone()), clock.get().duration_since(start).as_secs())
        };
        // Always busy: stop after the patience for one run, or at the end of a shorter limit.
        assert_eq!(compare(86_400, 10, &|_| true), (Err(BUSY), 610));
        let (result, took) = compare(60, 10, &|_| true);
        assert_eq!(result, Err(BUSY));
        assert!(took <= 60);
        // A long run that is refused at its end is repeated as well.
        assert_eq!(compare(86_400, 660, &|run| run == 2).0, Ok(json!(1)));
        // The first run waited for most of the time; the second one ran out of it.
        assert_eq!(compare(45, 10, &|run| run < 3).0, Err(BUSY));
        // The wait used the time that the other runs needed.
        assert_eq!(compare(120, 10, &|run| (2..8).contains(&run)).0, Err(BUSY));
        assert_eq!(compare(120, 10, &|_| false).0, Ok(json!(0)));
        // Without a wait, or when that made no difference, the limit was too short.
        assert_eq!(compare(50, 10, &|_| false).0, Err("reference_too_slow"));
        assert_eq!(compare(45, 10, &|run| run == 2).0, Err("reference_too_slow"));
    }

    #[test]
    fn cancellation_during_rest_or_cooling_prevents_a_retry() {
        for reason in ["reference_resting", "reference_too_warm"] {
            let mut runs = 0;
            let result = cooled_interruptible(|| { runs += 1; Err::<(), _>(reason) }, |_| Err("reference_cancelled"));
            assert_eq!(result, Err("reference_cancelled"));
            assert_eq!(runs, 1);
        }
    }

    #[test]
    fn a_warm_processor_gets_time_to_cool_down() {
        let warm = |refusals: usize, waits: bool| {
            let (mut runs, mut waited) = (0, 0);
            let result = cooled(|| { runs += 1; if runs <= refusals { Err("reference_too_warm") } else { Ok(runs) } },
                |time| { waited += time.as_secs(); waits });
            (result, runs, waited)
        };
        assert_eq!(warm(0, true), (Ok(1), 1, 0));
        assert_eq!(warm(2, true), (Ok(3), 3, 60));
        assert_eq!(warm(3, true), (Err("reference_too_warm"), 3, 60));
        assert_eq!(warm(3, false), (Err("reference_too_warm"), 1, 30));
        let mut runs = 0;
        assert_eq!(cooled(|| -> Result<(), _> { runs += 1; Err("reference_cancelled") }, |_| true), Err("reference_cancelled"));
        assert_eq!(runs, 1);
    }

    #[test]
    fn a_comparison_waits_out_the_longest_rest_and_no_longer() {
        let resting = |refusals: usize| {
            let (mut runs, mut waited) = (0, Duration::ZERO);
            let result = cooled(|| { runs += 1; if runs <= refusals { Err("reference_resting") } else { Ok(()) } },
                |time| { waited += time; true });
            (result, waited)
        };
        assert_eq!(resting(24), (Ok(()), crate::run_limits::RUN));
        assert_eq!(resting(31), (Err("reference_resting"), REST * 30));
    }

    #[test]
    fn a_pause_to_cool_down_does_not_count_in_the_forecast() {
        let clock = std::cell::Cell::new(Instant::now());
        let mut runs = 0;
        let result = compare_with_clock(Duration::from_millis(1500), false, |setting, _, _| {
            runs += 1;
            // The second run waited; at its pace the other seven would not fit.
            clock.set(clock.get() + Duration::from_millis(if runs == 2 { 500 } else { 1 }));
            let mut value = measured(setting, 10.0);
            value["took"] = json!(0.001);
            Ok(value)
        }, |_, _| (), |_| panic!("unexpected retry"), || clock.get());
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn a_refusal_a_change_or_no_time_gives_no_verdict() {
        let mut runs = 0;
        let refused = compare(Duration::from_secs(60), false, |setting, _, _| {
            runs += 1;
            if runs == 4 { Err("reference_cancelled") } else { Ok(measured(setting, 10.0)) }
        }, |_, _| ());
        assert_eq!((refused, runs), (Err("reference_cancelled"), 4));
        let mut runs = 0;
        for key in ["model_sha256", "runtime_identity", "placement", "context", "threads"] {
            runs = 0;
            let changed = compare(Duration::from_secs(60), false, |setting, _, _| {
                runs += 1;
                let mut value = measured(setting, 10.0);
                if runs == 4 { value[key] = if key == "threads" { json!([1, 1]) } else { json!("other") }; }
                Ok(value)
            }, |_, _| ());
            assert_eq!(changed, Err("reference_changed"), "{key}");
        }
        assert_eq!(runs, 4);
        for (reason, shown) in [("reference_runtime_not_ready", "reference_deadline"), ("reference_cancelled", "reference_cancelled"),
                                ("reference_teardown_failed", "reference_teardown_failed")] {
            let clock = std::cell::Cell::new(Instant::now());
            let late = compare_with_clock(Duration::from_millis(5), false, |_, _, left| {
                clock.set(clock.get() + left + Duration::from_millis(1));
                Err(reason)
            }, |_, _| (), |_| panic!("unexpected retry"), || clock.get());
            assert_eq!(late, Err(shown));
        }
        assert_eq!(compare(Duration::ZERO, false, |_, _, _| panic!("no run without time"), |_, _| ()), Err("reference_deadline"));
    }

    #[test]
    fn a_late_last_measurement_cannot_decide_the_winner() {
        let mut runs = 0;
        let clock = std::cell::Cell::new(Instant::now());
        let result = compare_with_clock(Duration::from_millis(100), false, |setting, _, left| {
            runs += 1;
            if runs == 3 * thread_settings::ROUNDS {
                clock.set(clock.get() + left + Duration::from_millis(1));
            }
            Ok(measured(setting, if setting == 1 { 8.0 } else { 10.0 }))
        }, |_, _| (), |_| panic!("unexpected retry"), || clock.get());
        assert_eq!(runs, 3 * thread_settings::ROUNDS);
        assert_eq!(result, Err("reference_deadline"));
    }

    #[test]
    fn a_comparison_that_cannot_finish_stops_early_and_one_run_stays_within_its_ceiling() {
        // After two 200 ms runs the forecast for seven further runs is 700 ms.
        // Exactly 1100 ms permits a third measurement, one millisecond less does not.
        for (limit, took, stops_after) in [(1_000, 200, 2), (1_099, 200, 2), (1_100, 200, 3), (1_700, 200, 3)] {
            let mut runs = 0;
            let clock = std::cell::Cell::new(Instant::now());
            let result = compare_with_clock(Duration::from_millis(limit), false, |setting, _, _| {
                runs += 1;
                clock.set(clock.get() + Duration::from_millis(took));
                Ok(measured(setting, 10.0))
            }, |_, _| (), |_| panic!("unexpected retry"), || clock.get());
            assert_eq!((result, runs), (Err("reference_too_slow"), stops_after));
        }
        let day = compare(Duration::from_secs(86_400), false, |setting, _, left| {
            assert_eq!(left, LAUNCHER_CEILING);
            Ok(measured(setting, 10.0))
        }, |_, _| ());
        assert!(day.is_ok());
    }

    #[test]
    fn the_card_is_one_more_row_and_can_win() {
        let mut runs = Vec::new();
        let mut last = (0, 0);
        let result = compare(Duration::from_secs(60), true, |setting, card, _| {
            runs.push((setting, card));
            let mut value = measured(setting, if card { 2.0 } else { 10.0 });
            value["card"] = json!(card);
            Ok(value)
        }, |done, planned| last = (done, planned)).unwrap();
        assert_eq!(runs[..5], [(0, false), (1, false), (2, false), (0, true), (0, true)]);
        assert_eq!((runs.len(), last), (12, (12, 12)));
        assert_eq!((&result["better"]["setting"], &result["card_refused"]), (&json!(3), &Value::Null));
        assert_eq!((&result["settings"][3]["card"], &result["settings"][3]["threads"]), (&json!(true), &json!([14, 28])));
    }

    #[test]
    fn only_a_card_refusal_can_survive_the_run_ceiling_with_session_time_left() {
        let expired = Instant::now();
        let later = expired + Duration::from_secs(60);
        let refused = Err("reference_card_unusable");
        assert_eq!(comparison_reply(refused.clone(), true, expired, later, expired), refused);
        assert_eq!(comparison_reply(refused.clone(), true, expired, expired, expired), Err("reference_deadline"));
        assert_eq!(comparison_reply(refused, false, expired, later, expired), Err("reference_run_too_long"));
        assert_eq!(comparison_reply(Ok(Value::Null), true, expired, later, expired), Err("reference_run_too_long"));
    }

    #[test]
    fn a_card_that_cannot_be_used_is_left_out_and_nothing_else_is() {
        // Refused at once, after it once worked, and in the last round.
        for works in [0, 1, 2] {
            let (mut on_card, mut last) = (0, (0, 0));
            let result = compare(Duration::from_secs(60), true, |setting, card, _| {
                on_card += usize::from(card);
                if card && on_card > works { return Err("reference_runtime_not_ready"); }
                let mut value = measured(setting, if card { 1.0 } else { [10.0, 8.0, 12.0][setting] });
                value["card"] = json!(card);
                Ok(value)
            }, |done, planned| last = (done, planned)).unwrap();
            assert_eq!((on_card, last), (works + 1, (9 + works, 9 + works)));
            assert_eq!((&result["better"]["setting"], &result["card_refused"]), (&json!(1), &json!("reference_runtime_not_ready")));
            assert_eq!(result["settings"].as_array().unwrap().len(), 3);
        }
        let stopped = |reason: &'static str| compare(Duration::from_secs(60), true,
            |setting, card, _| if card { Err(reason) } else { Ok(measured(setting, 10.0)) }, |_, _| ());
        for reason in ["reference_cancelled", "reference_teardown_failed", "reference_too_warm"] {
            assert_eq!(stopped(reason), Err(reason));
        }
        // A run that was asked for the card and used the processor.
        assert_eq!(compare(Duration::from_secs(60), true, |setting, _, _| Ok(measured(setting, 10.0)), |_, _| ()), Err("reference_changed"));
    }
}
