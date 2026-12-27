//! What one attempt says about doing something else at the same time.
use super::executor::{PhaseMeasurement, RateSummary};
use super::{Metric, Phase};
use std::collections::BTreeMap;

/// The rate of work beside something else, divided by its rate alone: 1 is no
/// change, 0.5 is half as fast. `low` and `high` compare the slowest repetition
/// on one side with the fastest on the other, over both times alone. What
/// changed by itself between those two widens them; what changed only while the
/// work ran beside something else does not. No confidence interval.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    pub low: f64,
    pub middle: f64,
    pub high: f64,
}

/// The rates that answer the question of an entry: one for each time that work
/// ran. Equal work at the same time counts together, and other work that ran
/// beside the work it starts with is left out. The range of such a sum is a bound: its parts need not have been
/// slowest in the same repetition. Missing or invalid evidence yields no rates.
pub fn answering(phases: &[Phase], rates: &[RateSummary]) -> Vec<RateSummary> {
    checked_answering(phases, rates).unwrap_or_default()
}

pub(super) fn checked_answering(phases: &[Phase], rates: &[RateSummary]) -> Option<Vec<RateSummary>> {
    if phases.is_empty() || phases.len() != rates.len() || rates.iter().any(|r| !r.is_valid()) { return None; }
    let mut answer = BTreeMap::<u64, RateSummary>::new();
    let compared = |phase: &Phase| phase.workload == phases[0].workload;
    let beside = |phase: &Phase| !compared(phase) && phases.iter().any(|p| compared(p) && p.start_ms == phase.start_ms);
    for (phase, rate) in phases.iter().zip(rates).filter(|(phase, _)| !beside(phase)) {
        answer.entry(phase.start_ms).and_modify(|sum| *sum = RateSummary { median: sum.median + rate.median,
            minimum: sum.minimum + rate.minimum, spread: sum.spread + rate.spread }).or_insert(*rate);
    }
    // Separate sums round independently, so only check for overflow after adding.
    if answer.values().any(|r| !r.median.is_finite() || !r.has_finite_bounds()) { return None; }
    Some(answer.into_values().collect())
}

/// Check the declared work, order and units even when some rates are missing.
pub fn session_shape(phases: &[Phase], measured: &[PhaseMeasurement]) -> bool {
    measured.len() == phases.len() && phases.iter().zip(measured).enumerate().all(|(index, (plan, result))| {
        let metric = if plan.workload.is_memory() { Metric::BytesPerSecond } else { Metric::CorrectWorkPerSecond };
        result.phase_index == index && result.repetitions == super::session::REPETITIONS
            && result.correct_units == plan.max_units && result.metric == metric
            && plan.workload.definition().metrics.contains(&metric)
    })
}

/// Validate a complete live attempt before recording it or planning another run.
pub fn measured_answer(phases: &[Phase], measured: &[PhaseMeasurement]) -> Option<Vec<RateSummary>> {
    if !session_shape(phases, measured) { return None; }
    let rates = measured.iter().map(|phase| phase.rate).collect::<Option<Vec<_>>>()?;
    checked_answering(phases, &rates)
}

/// For work that ran alone, then beside something else, then alone again;
/// `None` for any other entry or a missing rate.
pub fn change(phases: &[Phase], rates: &[RateSummary]) -> Option<Change> {
    let [before, beside, after] = answering(phases, rates)[..] else { return None };
    let change = Change {
        low: beside.minimum / before.upper_bound().max(after.upper_bound()),
        middle: beside.median * 2.0 / (before.median + after.median),
        high: beside.upper_bound() / before.minimum.min(after.minimum),
    };
    [change.low, change.middle, change.high].iter().all(|value| value.is_finite() && *value > 0.0).then_some(change)
}

#[cfg(test)]
mod tests {
    use super::super::reviewed;
    use super::*;

    fn rate(minimum: f64, median: f64, maximum: f64) -> RateSummary {
        RateSummary { median, minimum, spread: maximum - minimum }
    }

    fn beside_memory() -> Vec<Phase> {
        reviewed::candidates(reviewed::Kind::BesideMemory).swap_remove(0).scenario.phases
    }

    #[test]
    fn only_work_beside_the_compared_work_is_left_out() {
        let mut phases = beside_memory();
        let rates = [rate(1.0, 1.0, 1.0), rate(2.0, 2.0, 2.0), rate(3.0, 3.0, 9.0), rate(4.0, 4.0, 4.0)];
        assert_eq!(answering(&phases, &rates), [rates[0], rates[1], rates[3]]);
        assert_eq!(answering(&[], &[]), []);
        // One after the other, each kind of work answers for itself.
        for (at, phase) in phases.iter_mut().enumerate() { phase.start_ms = at as u64; }
        assert_eq!(answering(&phases, &rates), rates);
    }

    #[test]
    fn rounding_the_range_cannot_put_the_median_outside_the_change() {
        let mut rates = [rate(1.0, 1.0, 1.0); 4];
        rates[1] = rate(0.2, 0.9, 0.9);
        let seen = change(&beside_memory(), &rates).unwrap();
        assert_eq!(seen.high, seen.middle);
    }

    #[test]
    fn a_change_covers_the_drift_between_the_times_alone() {
        let phases = beside_memory();
        // The memory reader has a rate of its own, which says nothing about the work.
        let steady = [rate(90.0, 100.0, 100.0), rate(40.0, 50.0, 60.0), rate(1e9, 2e9, 3e9), rate(90.0, 100.0, 100.0)];
        assert_eq!(change(&phases, &steady), Some(Change { low: 0.4, middle: 0.5, high: 60.0 / 90.0 }));
        // The computer became twice as slow by itself: the range now holds 1, no change.
        let mut drifted = steady;
        drifted[3] = rate(45.0, 50.0, 50.0);
        let seen = change(&phases, &drifted).unwrap();
        assert!(seen.low == 0.4 && seen.high > 1.0, "{seen:?}");
        assert_eq!(seen.middle, 50.0 / 75.0, "both times alone count");
    }

    #[test]
    fn equal_work_at_the_same_time_counts_together() {
        for (entry, threads) in reviewed::candidates(reviewed::Kind::ManyThreads).iter().zip([2.0, 4.0, 8.0, 16.0, 32.0]) {
            let phases = &entry.scenario.phases;
            let mut rates = vec![rate(80.0, 90.0, 95.0); phases.len()];
            (rates[0], *rates.last_mut().unwrap()) = (rate(100.0, 100.0, 100.0), rate(100.0, 100.0, 100.0));
            let seen = change(phases, &rates).unwrap();
            for (seen, one) in [(seen.low, 0.8), (seen.middle, 0.9), (seen.high, 0.95)] {
                assert!((seen / threads - one).abs() < 1e-12, "{threads} {seen}");
            }
        }
    }

    #[test]
    fn work_that_is_not_compared_or_misses_a_rate_has_no_change() {
        let phases = beside_memory();
        let rates = [rate(1.0, 1.0, 1.0); 4];
        assert!(change(&phases, &rates).is_some());
        assert_eq!(change(&phases, &[rate(1.0, 100.0, 1.0); 4]), None);
        assert_eq!(change(&phases, &rates[..3]), None);
        assert_eq!(change(&phases[..1], &rates[..1]), None);
        // Threads that read together have one rate, their sum, and nothing to compare it with.
        let entry = reviewed::candidates(reviewed::Kind::WholeMemory).swap_remove(2);
        let read = [rate(90.0, 100.0, 110.0); 4];
        assert_eq!(answering(&entry.scenario.phases, &read), [rate(360.0, 400.0, 440.0)]);
        assert_eq!(change(&entry.scenario.phases, &read), None);
        assert_eq!(change(&phases, &[rate(0.0, 0.0, 0.0); 4]), None);
    }
}
