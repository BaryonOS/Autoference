//! What one attempt says about doing something else at the same time.
use super::executor::RateSummary;
use super::Phase;

/// The rate of work beside something else, divided by its rate alone: 1 is no
/// change, 0.5 is half as fast. `low` and `high` compare the slowest repetition
/// on one side with the fastest on the other, over both times alone, so what
/// changed by itself widens them. A range that was seen, not a confidence interval.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    pub low: f64,
    pub middle: f64,
    pub high: f64,
}

/// For work that ran alone, then with other phases, then alone again; `None` for
/// any other order. Equal work at the same time counts together.
pub fn change(phases: &[Phase], rates: &[RateSummary]) -> Option<Change> {
    let [before, beside @ .., after] = phases else { return None };
    let [rate_before, rates_beside @ .., rate_after] = rates else { return None };
    let start = beside.first()?.start_ms;
    if rates.len() != phases.len() || before.workload != after.workload
        || !(before.start_ms < start && start < after.start_ms) || beside.iter().any(|phase| phase.start_ms != start)
    {
        return None;
    }
    let same = || beside.iter().zip(rates_beside).filter(|(phase, _)| phase.workload == before.workload).map(|(_, rate)| rate);
    let fastest = |rate: &RateSummary| rate.minimum + rate.spread;
    let change = Change {
        low: same().map(|rate| rate.minimum).sum::<f64>() / fastest(rate_before).max(fastest(rate_after)),
        middle: same().map(|rate| rate.median).sum::<f64>() * 2.0 / (rate_before.median + rate_after.median),
        high: same().map(fastest).sum::<f64>() / rate_before.minimum.min(rate_after.minimum),
    };
    [change.low, change.middle, change.high].iter().all(|value| value.is_finite() && *value > 0.0).then_some(change)
}

#[cfg(test)]
mod tests {
    use super::super::{reviewed, Workload};
    use super::*;

    fn rate(minimum: f64, median: f64, maximum: f64) -> RateSummary {
        RateSummary { median, minimum, spread: maximum - minimum }
    }

    fn beside_memory() -> Vec<Phase> {
        reviewed::candidates(reviewed::Kind::BesideMemory).swap_remove(0).scenario.phases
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
    }

    #[test]
    fn equal_work_at_the_same_time_counts_together() {
        let mut phases = beside_memory();
        phases[2].workload = phases[0].workload;
        let rates = [rate(100.0, 100.0, 100.0), rate(80.0, 90.0, 95.0), rate(80.0, 90.0, 95.0), rate(100.0, 100.0, 100.0)];
        assert_eq!(change(&phases, &rates), Some(Change { low: 1.6, middle: 1.8, high: 1.9 }));
    }

    #[test]
    fn another_order_or_a_missing_rate_has_no_change() {
        let phases = beside_memory();
        let rates = [rate(1.0, 1.0, 1.0); 4];
        assert!(change(&phases, &rates).is_some());
        assert_eq!(change(&phases, &rates[..3]), None);
        assert_eq!(change(&phases[..1], &rates[..1]), None);
        let edited = |edit: fn(&mut Vec<Phase>)| { let mut phases = phases.clone(); edit(&mut phases); change(&phases, &rates) };
        assert_eq!(edited(|phases| phases[3].workload = Workload::CpuInteger), None);
        assert_eq!(edited(|phases| phases[2].start_ms += 1), None);
        assert_eq!(edited(|phases| for phase in phases { phase.start_ms = 0 }), None);
        assert_eq!(change(&phases, &[rate(0.0, 0.0, 0.0); 4]), None);
    }
}
