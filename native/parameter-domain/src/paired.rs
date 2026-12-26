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

#[cfg(test)]
mod tests {
    use super::*;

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
