use super::{tests::{config, cost, ledger}, FidelityBudget, Outcome, RequestFailure, Refusal, Reservation, SelectionKind};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

fn reserved() -> (FidelityBudget, Reservation) {
    let mut budget = ledger();
    let reservation = budget.reserve_screen(&config(64), SelectionKind::Guided, &cost(70), 0).unwrap();
    (budget, reservation)
}

#[test]
fn stale_and_cancelled_phases_never_launch() {
    let (mut budget, current) = reserved();
    let (_, foreign) = reserved();
    let stale = budget.run_screen(&foreign, Instant::now(), &AtomicBool::new(false),
        |_, _| panic!("foreign launch"), |_| panic!("foreign record"));
    assert_eq!(stale, Err(Refusal::StaleReservation));
    assert!(budget.attempts().is_empty());

    let cancelled = budget.run_screen(&current, Instant::now(), &AtomicBool::new(true),
        |_, _| panic!("cancelled launch"), |_| panic!("cancelled record"));
    assert_eq!(cancelled, Ok(Outcome::Aborted));
    assert_eq!(budget.attempts().len(), 1);
    assert_eq!(budget.attempts()[0].outcome, Outcome::Aborted);
}

#[test]
fn elapsed_reservation_stops_before_launch() {
    let (mut budget, current) = reserved();
    let start = Instant::now() - Duration::from_secs(1);
    let expired = budget.run_screen(&current, start, &AtomicBool::new(false),
        |_, _| panic!("late launch"), |_| panic!("late record"));
    assert_eq!(expired, Ok(Outcome::DeadlineExceeded));
    assert!(budget.halted());
}

#[test]
fn failed_cleanup_halts_even_after_a_negative_result() {
    let (mut budget, current) = reserved();
    let result = budget.run_screen(&current, Instant::now(), &AtomicBool::new(false),
        |_, _| (Err(RequestFailure::Negative), false), |_| panic!("unconfirmed cleanup"));
    assert_eq!(result, Ok(Outcome::CleanupUnconfirmed));
    assert!(budget.halted());
}

#[test]
fn request_failures_stay_distinct_and_never_admit_a_final() {
    for (failure, expected) in [(RequestFailure::Negative, Outcome::Negative),
        (RequestFailure::Aborted, Outcome::Aborted), (RequestFailure::Invalid, Outcome::Invalid)] {
        let (mut budget, current) = reserved();
        let result = budget.run_screen(&current, Instant::now(), &AtomicBool::new(false),
            |_, _| (Err(failure), true), |_| panic!("no measured sample"));
        assert_eq!(result, Ok(expected));
        let attempt = &budget.attempts()[0];
        assert_eq!(attempt.outcome, expected);
        let elapsed = attempt.finished_elapsed_ms;
        assert_eq!(budget.reserve_final(&config(64), &cost(1), elapsed).unwrap_err(), Refusal::ScreenRequired);
    }
}

#[test]
fn submillisecond_overrun_halts_without_changing_the_inclusive_ledger_boundary() {
    let (mut budget, current) = reserved();
    let limit = Duration::from_millis(current.not_after_ms());
    assert_eq!(budget.finish_at(&current, limit + Duration::from_nanos(1),
        super::Observation::Aborted, true), Ok(Outcome::DeadlineExceeded));
    assert!(budget.halted());

    let (mut exact, current) = reserved();
    assert_eq!(exact.finish(&current, current.not_after_ms(), super::Observation::Negative, true),
        Ok(Outcome::Negative));
    assert!(!exact.halted());
}

#[test]
fn the_largest_budget_never_leaves_a_busy_reservation() {
    let mut budget = ledger();
    budget.deadline_ms = u64::MAX;
    budget.protected_left = 0;
    budget.ordinary_left = u64::MAX - budget.cleanup_ms;
    let reservation = budget.reserve_screen(&config(64), SelectionKind::Guided,
        &cost(budget.ordinary_left), 0).unwrap();
    let start = Instant::now();
    let deadline = start.checked_add(Duration::from_millis(reservation.not_after_ms()));
    let mut launched = false;
    let outcome = budget.run_screen(&reservation, start, &AtomicBool::new(false),
        |_, limit| {
            assert_eq!(deadline, Some(limit));
            launched = true;
            (Err(RequestFailure::Aborted), true)
        }, |_| panic!("no samples"));
    assert_eq!(outcome, Ok(Outcome::Aborted));
    assert_eq!(launched, deadline.is_some());
    assert!(budget.active.is_none());
    assert_eq!(budget.attempts().len(), 1);
}
