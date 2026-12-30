//! Compare paired cold and warm timings from one fixed workload.
//! The caller owns comparability, measurement, consent and activation.

/// Rounds before a setting can be called better. Each round measures every
/// setting once.
pub const ROUNDS: usize = 3;
/// The share of time a setting must save in every round. An engineering
/// margin, not a statistical bound.
pub const MARGIN: f64 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    /// Not every setting was measured in every round.
    Unfinished,
    /// No other setting was clearly faster.
    KeepStandard,
    /// This setting saved at least `least_saving` of the time in every round.
    Better { setting: usize, least_saving: f64 },
}

/// Setting zero is the baseline. Read an immutable rectangular snapshot by
/// (round, setting), returning (cold, warm) in the same time unit throughout.
/// Missing or invalid observations anywhere prevent a decision. A tie keeps
/// the first winner. No timing matrix is allocated or copied.
pub fn verdict(
    settings: usize,
    rounds: usize,
    sample: impl Fn(usize, usize) -> Option<(f64, f64)>,
) -> Verdict {
    if settings == 0 || rounds < ROUNDS {
        return Verdict::Unfinished;
    }
    let read = |r, s| {
        sample(r, s).filter(|&(cold, warm)| {
            cold.is_finite() && cold > 0.0 && warm.is_finite() && warm > 0.0
        })
    };
    let mut best = Verdict::KeepStandard;
    let mut most = 0.0;
    if settings == 1 && (0..rounds).any(|r| read(r, 0).is_none()) {
        return Verdict::Unfinished;
    }
    for setting in 1..settings {
        let mut least = f64::INFINITY;
        let mut slower = false;
        for r in 0..rounds {
            let Some((cold, warm)) = read(r, setting) else {
                return Verdict::Unfinished;
            };
            let Some((base_cold, base_warm)) = read(r, 0) else {
                return Verdict::Unfinished;
            };
            least = least.min(1.0 - cold / base_cold);
            slower |= warm > base_warm * (1.0 + MARGIN);
        }
        if least >= MARGIN && !slower && least > most {
            most = least;
            best = Verdict::Better {
                setting,
                least_saving: least,
            };
        }
    }
    best
}

/// A reversible timing recommendation, never authority to change settings.
/// Use revision-bound identities when the same value can recur. The caller
/// must recheck scope, consent and eligibility atomically at each change.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RecommendationV1<T> {
    previous: T,
    proposed: T,
}

impl<T: Copy + Eq> RecommendationV1<T> {
    /// Abstain if another choice has superseded the measured baseline.
    pub fn propose(&self, current: T) -> Option<T> {
        (current == self.previous).then_some(self.proposed)
    }

    /// Never undo an intervening choice or restore a disallowed baseline.
    pub fn rollback(&self, current: T, eligible: impl FnOnce(T) -> bool) -> Option<T> {
        (current == self.proposed && eligible(self.previous)).then_some(self.previous)
    }
}

/// Smallest paired cold-time saving relative to the incumbent, only if
/// every round meets the cold margin and respects the warm-time limit.
pub fn least_saving_v1<T: Copy + Eq>(
    current: T,
    candidate: T,
    rounds: usize,
    sample: impl Fn(usize, T) -> Option<(f64, f64)>,
) -> Option<f64> {
    if current == candidate {
        return None;
    }
    let result = verdict(2, rounds, |r, s| sample(r, [current, candidate][s]));
    match result {
        Verdict::Better { least_saving, .. } => Some(least_saving),
        Verdict::KeepStandard | Verdict::Unfinished => None,
    }
}

/// Compare one candidate against the actual incumbent in the same rounds.
/// Supply a bounded immutable snapshot of comparable cold and warm timings.
/// No advice means leave the current setting alone.
pub fn recommend_v1<T: Copy + Eq>(
    current: T,
    candidate: T,
    rounds: usize,
    sample: impl Fn(usize, T) -> Option<(f64, f64)>,
) -> Option<RecommendationV1<T>> {
    least_saving_v1(current, candidate, rounds, sample)?;
    Some(RecommendationV1 {
        previous: current,
        proposed: candidate,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advice_is_conditional_in_both_directions() {
        let sample = |_, setting| match setting {
            4 => Some((100.0, 100.0)),
            8 => Some((80.0, 105.0)),
            9 => Some((70.0, 106.0)),
            _ => None,
        };
        assert!((least_saving_v1(4, 8, ROUNDS, sample).unwrap() - 0.2).abs() < 1e-9);
        let advice = recommend_v1(4, 8, ROUNDS, sample).unwrap();
        assert_eq!(advice.propose(4), Some(8));
        assert_eq!(advice.propose(6), None);
        assert_eq!(advice.rollback(8, |old| old == 4), Some(4));
        assert_eq!(advice.rollback(8, |_| false), None);
        assert_eq!(advice.rollback(6, |_| panic!("stale")), None);
        for (old, new) in [(4, 4), (4, 9), (8, 4), (6, 8), (4, 6)] {
            assert_eq!(least_saving_v1(old, new, ROUNDS, sample), None);
            assert_eq!(recommend_v1(old, new, ROUNDS, sample), None);
        }
        assert_eq!(recommend_v1(4, 8, ROUNDS - 1, sample), None);
    }

    #[test]
    fn only_a_complete_baseline_can_be_kept() {
        assert_eq!(verdict(1, ROUNDS, |_, _| None), Verdict::Unfinished);
        assert_eq!(
            verdict(1, ROUNDS, |_, _| Some((1.0, 1.0))),
            Verdict::KeepStandard
        );
        assert_eq!(
            verdict(2, ROUNDS, |_, s| Some((1.0, s as f64))),
            Verdict::Unfinished
        );
    }

    #[test]
    fn paired_results_match_integer_percentages_across_all_three_rounds() {
        // Two alternatives, each with five possible observations in each round.
        let cases = [(80, 100), (95, 105), (96, 100), (70, 106), (90, 90)];
        for mut code in 0..cases.len().pow(6) {
            let mut rows = [[(100, 100); 3]; 3];
            for row in &mut rows {
                for cell in &mut row[1..] {
                    *cell = cases[code % cases.len()];
                    code /= cases.len();
                }
            }
            // With a baseline of 100, the largest cold time determines
            // the minimum saving. Break ties by the original column index.
            let expected = (1..=2)
                .filter_map(|s| {
                    let cold = rows.iter().map(|row| row[s].0).max()?;
                    (cold <= 95 && rows.iter().all(|row| row[s].1 <= 105)).then_some((cold, s))
                })
                .min();
            let result = verdict(3, 3, |r, s| {
                let (cold, warm) = rows[r][s];
                Some((f64::from(cold), f64::from(warm)))
            });
            match (expected, result) {
                (None, Verdict::KeepStandard) => {}
                (
                    Some((cold, s)),
                    Verdict::Better {
                        setting,
                        least_saving,
                    },
                ) => {
                    assert_eq!(setting, s);
                    assert!((least_saving * 100.0 - f64::from(100 - cold)).abs() < 1e-10);
                }
                other => panic!("unexpected comparison: {other:?}"),
            }
        }
    }
}
