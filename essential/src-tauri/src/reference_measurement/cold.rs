//! A user-initiated, descriptive CPU comparison. No profile or research publication.
use super::*;
use autoference_core::research_selection::{Budget, Cost, Direction, Metric, ObjectiveScope, fidelity::Outcome};
use autoference_storage::screen_record::session::linux::CpuPlan;
use std::path::Path;

const FAILED: &str = "cold_unavailable";
const CLEANUP_MS: u64 = 30_000;

// Hard caps, not speed predictions. Reserve two short screens, two longer
// validations and time for admission, busy checks and durable writes.
fn limits(left: Duration) -> Option<(Budget, Cost, Cost)> {
    let ms = u64::try_from(left.as_millis()).ok()?.checked_sub(CLEANUP_MS)?;
    let unit = (ms / 10).min(LAUNCHER_CEILING.as_millis() as u64 / 3);
    if unit == 0 { return None; }
    let cost = |upper| Cost { unit: "ms".into(), upper };
    Some((Budget { unit: "ms".into(), total: 8 * unit, protected: 2 * unit, max_choices: 2 },
        cost(unit), cost(3 * unit)))
}

fn objective() -> ObjectiveScope {
    ObjectiveScope { domain: "inference".into(), workload: "v6-cold-screen-512-64".into(),
        protocol: "native-sse-cold512-gen64-v6-evidence-log4-q8_0".into(), objective: "gen".into(),
        metrics: vec![Metric { name: "gen".into(), unit: "tokens/s".into(),
            direction: Direction::Maximize, limit: None }] }
}

pub(super) fn measure(selection: &ReferenceSelection, held: Handover<'_>,
    (home, state, program): (&Path, &Path, &Path), id: [u32; 2], run: &ReferenceRun,
    end: Instant, validate: impl Fn() -> Result<(), &'static str>) -> Result<Value, &'static str>
{
    let cancel = &run.cancel;
    let check = || {
        if cancel.load(Ordering::Acquire) { return Err("reference_cancelled"); }
        if Instant::now() >= end { return Err(FAILED); }
        validate()
    };
    check()?;
    let name = format!("cpu-{:08x}{:08x}", id[0], id[1]);
    let plan = CpuPlan::observe(selection, held, &name, end, cancel).map_err(|_| FAILED)?;
    let pair = plan.configurations().get(..2).ok_or(FAILED)?;
    check()?;
    let mut db = plan.open_for_comparison(home, state, end, cancel).map_err(|_| FAILED)?;
    check()?;
    let left = end.saturating_duration_since(Instant::now());
    let (funds, screen, full) = limits(left).ok_or(FAILED)?;
    let mut session = plan.start(&mut db, home, objective(), &funds,
        left.as_millis() as u64, CLEANUP_MS).map_err(|_| FAILED)?;
    let result = (|| {
        for (index, cell) in pair.iter().cycle().take(4).enumerate() {
            run.progress.store(((index as u64) << 32) | 4, Ordering::Release);
            check()?;
            if reference_compare::checked_others_busy_with(|pause| run.wait(pause, end))? {
                return Err(FAILED);
            }
            check()?;
            if index < 2 {
                let outcome = plan.screen_setting(&mut session, program, cell, &screen, cancel);
                if outcome != Ok(Some(Outcome::StructurallyEligibleScreen)) { return Err(FAILED); }
            } else {
                let outcome = plan.run_final(&mut session, program, cell, &full, cancel);
                if outcome != Ok(Outcome::FinalUnqualified) { return Err(FAILED); }
            }
        }
        check()?;
        let rates = plan.compare_rates(&mut session, &pair[1]).map_err(|_| FAILED)?;
        Ok(comparison_result(rates))
    })();
    session.finish().map_err(|_| FAILED)?;
    check()?;
    result
}

fn comparison_result([generation, prefill]: [autoference_storage::screen_record::session::Comparison; 2]) -> Value {
    use autoference_core::research_selection::fidelity::ObservedRateRange;
    let bounds = |rate: ObservedRateRange| [rate.lower, rate.upper];
    json!({"schema":"essential-cold-comparison-v2",
        "baseline":{"generation":bounds(generation.baseline),"prefill":bounds(prefill.baseline)},
        "candidate":{"generation":bounds(generation.candidate),"prefill":bounds(prefill.candidate)}})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparison_keeps_each_rate_with_its_setting_and_omits_scores() {
        use autoference_core::research_selection::fidelity::ObservedRateRange;
        use autoference_storage::screen_record::session::Comparison;
        let rate = |lower| ObservedRateRange { lower, score: lower + 0.5, upper: lower + 1.0 };
        let result = comparison_result([
            Comparison { baseline: rate(11.0), candidate: rate(13.0) },
            Comparison { baseline: rate(101.0), candidate: rate(201.0) },
        ]);
        assert_eq!(result, json!({"schema":"essential-cold-comparison-v2",
            "baseline":{"generation":[11.0,12.0],"prefill":[101.0,102.0]},
            "candidate":{"generation":[13.0,14.0],"prefill":[201.0,202.0]}}));
    }

    #[test]
    fn comparison_never_spends_cleanup_or_extends_the_launcher_limit() {
        assert!(limits(Duration::from_millis(CLEANUP_MS + 9)).is_none());
        for minutes in [1, 5, 10, 30, 1440] {
            let time = Duration::from_secs(minutes * 60);
            let (funds, screen, full) = limits(time).unwrap();
            assert_eq!(funds.protected, 2 * screen.upper);
            assert_eq!(funds.total, funds.protected + 2 * full.upper);
            assert!(funds.total + CLEANUP_MS < time.as_millis() as u64);
            assert!(full.upper <= LAUNCHER_CEILING.as_millis() as u64);
        }
    }
}
