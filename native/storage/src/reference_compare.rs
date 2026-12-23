//! Compare the thread settings of one model by repeating the supervised
//! reference run (`reference_run`). One time limit covers the whole
//! comparison. A run stopped because other programs needed the memory or the
//! disk is repeated a few times, and the result says how often. Any other
//! refusal ends the comparison without a verdict.
use autoference_core::thread_settings::{self, Threads, Times, Verdict};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub const SCHEMA: &str = "essential-settings-comparison-v1";
/// Repeats allowed in one whole comparison.
const REPEATS: usize = 3;

/// What keeps a computer busy often ends within seconds.
const PAUSE: Duration = if cfg!(test) { Duration::ZERO } else { Duration::from_secs(5) };

/// shortcut: one fixed share of all processors, until measured what other work changes a verdict.
const BUSY: f64 = 0.1;

/// The part of all processor time between two readings of `/proc/stat` that was used.
fn used(before: &str, after: &str) -> Option<f64> {
    let read = |text: &str| {
        let times = text.lines().next()?.strip_prefix("cpu ")?.split_whitespace().take(8)
            .map(|n| n.parse().ok()).collect::<Option<Vec<u64>>>()?;
        // Waiting for a disk (the fifth) leaves the processor free.
        (times.len() == 8).then(|| (times.iter().sum::<u64>(), times[3] + times[4]))
    };
    let ((all, free), (all_after, free_after)) = (read(before)?, read(after)?);
    let passed = all_after.checked_sub(all).filter(|n| *n > 0)?;
    Some(1.0 - (free_after.saturating_sub(free) as f64 / passed as f64).min(1.0))
}

/// Whether other programs use the processor now; ask it between the runs, when no model runs.
pub fn others_busy() -> bool {
    let read = || std::fs::read_to_string("/proc/stat").unwrap_or_default();
    let before = read();
    std::thread::sleep(Duration::from_millis(500));
    used(&before, &read()).is_some_and(|share| share > BUSY)
}

/// Out of time inside a run shows up as whatever the run was doing then.
pub fn named(reason: &'static str, end: Instant) -> &'static str {
    if Instant::now() < end || ["reference_cancelled", "reference_teardown_failed"].contains(&reason) { reason } else { "reference_deadline" }
}

/// `measure(setting, time left)` is one supervised run; `progress` receives
/// the finished and planned runs. The planned number is known after the
/// first run, which says how many settings this computer has.
pub fn compare(
    limit: Duration,
    mut measure: impl FnMut(usize, Duration) -> Result<Value, &'static str>,
    mut progress: impl FnMut(usize, usize),
) -> Result<Value, &'static str> {
    const FAILED: &str = "reference_supervisor_failed";
    let end = Instant::now() + limit;
    let mut repeated = 0;
    let mut run = |setting| loop {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err("reference_deadline");
        }
        match measure(setting, left) {
            Err(reason) if named(reason, end) != reason => return Err("reference_deadline"),
            Err("reference_computer_busy") if repeated < REPEATS => {
                repeated += 1;
                std::thread::sleep(PAUSE.min(end.saturating_duration_since(Instant::now())));
            }
            result => return result,
        }
    };
    let first = run(0)?;
    let settings = first["settings"].as_u64().and_then(|n| usize::try_from(n).ok())
        .filter(|n| (1..=8).contains(n)).ok_or(FAILED)?;
    let planned = settings * thread_settings::ROUNDS;
    let same = |value: &Value| ["model_sha256", "runtime_identity", "placement", "settings", "context"].iter()
        .all(|key| value[*key] == first[*key]);
    let mut threads: Vec<Option<Threads>> = vec![None; settings];
    let mut rounds = vec![vec![None; settings]; thread_settings::ROUNDS];
    let (mut done, mut busy) = (0, false);
    for (round, times) in rounds.iter_mut().enumerate() {
        for setting in thread_settings::order(settings, round) {
            let value = if done == 0 { first.clone() } else { run(setting)? };
            let count = |i: usize| value["threads"][i].as_u64().and_then(|n| u32::try_from(n).ok());
            let used = Threads { generation: count(0).ok_or(FAILED)?, prompt: count(1).ok_or(FAILED)? };
            // The model, the AI software or the processors changed meanwhile.
            if !same(&value) || threads[setting].is_some_and(|earlier| earlier != used) {
                return Err("reference_changed");
            }
            threads[setting] = Some(used);
            times[setting] = Some(Times::from_manifest(&value["measurement"]).ok_or(FAILED)?);
            busy |= value["busy"] == true;
            done += 1;
            progress(done, planned);
        }
    }
    let better = match thread_settings::verdict(settings, &rounds) {
        Verdict::Unfinished => return Err(FAILED),
        Verdict::KeepStandard => Value::Null,
        Verdict::Better { setting, least_saving } => json!({"setting": setting, "least_saving": least_saving}),
    };
    let listed: Vec<_> = threads.iter().enumerate().map(|(setting, used)| json!({
        "threads": used.map(|t| [t.generation, t.prompt]),
        "seconds": rounds.iter().map(|round| round[setting].map(|t| [t.cold, t.warm])).collect::<Vec<_>>(),
    })).collect();
    Ok(json!({"schema": SCHEMA, "model_sha256": first["model_sha256"], "runtime_identity": first["runtime_identity"],
        "placement": first["placement"], "context": first["context"], "settings": listed, "better": better,
        "repeated": repeated, "busy": busy}))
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
        let result = compare(Duration::from_secs(60), |setting, _| {
            runs.push(setting);
            Ok(measured(setting, [10.0, 8.0, 12.0][setting]))
        }, |done, planned| seen.push((done, planned))).unwrap();
        assert_eq!(runs, [0, 1, 2, 2, 1, 0, 0, 1, 2]);
        assert_eq!((seen[0], seen.len(), seen[8]), ((1, 9), 9, (9, 9)));
        assert_eq!(result["better"]["setting"], 1);
        assert_eq!(result["settings"][1], json!({"threads": [14, 14], "seconds": [[8.0, 8.0], [8.0, 8.0], [8.0, 8.0]]}));
    }

    #[test]
    fn other_work_before_any_run_is_reported() {
        for (busy_run, busy) in [(0, false), (1, true), (9, true)] {
            let mut runs = 0;
            let result = compare(Duration::from_secs(60), |setting, _| {
                runs += 1;
                let mut value = measured(setting, 10.0);
                value["busy"] = json!(runs == busy_run);
                Ok(value)
            }, |_, _| ()).unwrap();
            assert_eq!(result["busy"], busy);
        }
        let stat = |user: u64, idle: u64, wait: u64| format!("cpu  {user} 0 0 {idle} {wait} 0 0 0 0 0\ncpu0 1 1 1 1 1 1 1 1 0 0\n");
        assert_eq!(used(&stat(100, 100, 0), &stat(125, 150, 25)), Some(0.25));
        for after in [stat(100, 100, 0), stat(1, 1, 0), "cpu 1 2".into(), String::new()] {
            assert_eq!(used(&stat(100, 100, 0), &after), None, "{after}");
        }
    }
    #[test]
    fn no_clear_difference_keeps_the_standard() {
        let result = compare(Duration::from_secs(60), |setting, _| Ok(measured(setting, 10.0)), |_, _| ()).unwrap();
        assert_eq!(result["better"], Value::Null);
    }

    #[test]
    fn a_busy_moment_repeats_that_run_a_few_times_and_is_reported() {
        let busy = |refusals: usize| {
            let mut runs = Vec::new();
            let result = compare(Duration::from_secs(60), |setting, _| {
                runs.push(setting);
                if (2..2 + refusals).contains(&runs.len()) { Err("reference_computer_busy") } else { Ok(measured(setting, 10.0)) }
            }, |_, _| ());
            (result, runs)
        };
        let (result, runs) = busy(3);
        assert_eq!((result.unwrap()["repeated"].as_u64(), runs), (Some(3), vec![0, 1, 1, 1, 1, 2, 2, 1, 0, 0, 1, 2]));
        assert_eq!(busy(4), (Err("reference_computer_busy"), vec![0, 1, 1, 1, 1]));
    }

    #[test]
    fn a_refusal_a_change_or_no_time_gives_no_verdict() {
        let mut runs = 0;
        let refused = compare(Duration::from_secs(60), |setting, _| {
            runs += 1;
            if runs == 4 { Err("reference_cancelled") } else { Ok(measured(setting, 10.0)) }
        }, |_, _| ());
        assert_eq!((refused, runs), (Err("reference_cancelled"), 4));
        let mut runs = 0;
        for key in ["model_sha256", "runtime_identity", "placement", "context", "threads"] {
            runs = 0;
            let changed = compare(Duration::from_secs(60), |setting, _| {
                runs += 1;
                let mut value = measured(setting, 10.0);
                if runs == 4 { value[key] = if key == "threads" { json!([1, 1]) } else { json!("other") }; }
                Ok(value)
            }, |_, _| ());
            assert_eq!(changed, Err("reference_changed"), "{key}");
        }
        assert_eq!(runs, 4);
        for (reason, shown) in [("reference_runtime_not_ready", "reference_deadline"), ("reference_cancelled", "reference_cancelled")] {
            let late = compare(Duration::from_millis(5), |_, left| {
                std::thread::sleep(left + Duration::from_millis(1));
                Err(reason)
            }, |_, _| ());
            assert_eq!(late, Err(shown));
        }
        assert_eq!(compare(Duration::ZERO, |_, _| panic!("no run without time"), |_, _| ()), Err("reference_deadline"));
    }
}
