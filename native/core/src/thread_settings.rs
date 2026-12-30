//! Which thread counts to compare for one model on one computer, and whether
//! another one is clearly faster than the standard. Only thread counts
//! and the use of the graphics card differ:
//! model, context, KV precision and batch sizes stay as they are, so a faster
//! answer never comes from a smaller model, a shorter context or lower
//! precision. No process, path or stored state.
use serde_json::Value;

pub use autoference_parameter_domain::paired::{Verdict, MARGIN, ROUNDS};
use autoference_parameter_domain::paired;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Threads {
    /// While writing the answer.
    pub generation: u32,
    /// While reading the prompt.
    pub prompt: u32,
    /// Every layer of the model on the graphics card.
    pub card: bool,
}

/// The settings to compare; the first is the standard of the reference run.
/// Equal ones are left out, so a computer without extra threads has fewer.
pub fn candidates(physical: u32, all: u32) -> Vec<Threads> {
    let mut found = Vec::new();
    for (generation, prompt) in [(physical, all), (physical, physical), (physical.div_ceil(2), all)] {
        let threads = Threads { generation, prompt, card: false };
        if generation > 0 && prompt > 0 && !found.contains(&threads) {
            found.push(threads);
        }
    }
    found
}

/// The order of one round. Every second round runs backwards, so a computer
/// that slowly gets warmer or busier does not favour the same setting.
pub fn order(settings: usize, round: usize) -> Vec<usize> {
    let mut order: Vec<_> = (0..settings).collect();
    if round % 2 == 1 {
        order.reverse();
    }
    order
}

/// Seconds for a new question and for one that repeats the earlier text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Times {
    pub cold: f64,
    pub warm: f64,
}

impl Times {
    /// The median times of one repeated reference manifest.
    pub fn from_manifest(manifest: &Value) -> Option<Self> {
        let seconds = |phase: &str| manifest["results"][phase]["metrics"]["wall"]["median"].as_f64()
            .filter(|value| value.is_finite() && *value > 0.0);
        Some(Self { cold: seconds("cold")?, warm: seconds("warm")? })
    }
}

/// `rounds[r][s]` is what setting `s` took in round `r`. A setting is better
/// only when it beats the standard of the same round by `MARGIN` on a new
/// question in every round, and is never slower than it by `MARGIN` on a
/// repeated one.
pub fn verdict(settings: usize, rounds: &[Vec<Option<Times>>]) -> Verdict {
    if rounds.iter().any(|row| row.len() != settings) { return Verdict::Unfinished; }
    paired::verdict(settings, rounds.len(), |r, s| rounds[r][s].map(|t| (t.cold, t.warm)))
}

/// Replay a head-to-head comparison without copying the saved rounds.
pub fn beats(rounds: &[Vec<Option<Times>>], candidate: usize, current: usize) -> bool {
    least_saving(rounds, candidate, current).is_some()
}

/// Return the smallest qualifying cold-time saving against the saved setting.
pub fn least_saving(rounds: &[Vec<Option<Times>>], candidate: usize, current: usize) -> Option<f64> {
    paired::least_saving_v1(current, candidate, rounds.len(), |r, s| {
        let t = rounds[r].get(s)?.as_ref()?;
        Some((t.cold, t.warm))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rounds(times: &[[(f64, f64); 2]]) -> Vec<Vec<Option<Times>>> {
        times.iter().map(|round| round.iter().map(|&(cold, warm)| Some(Times { cold, warm })).collect()).collect()
    }

    #[test]
    fn the_standard_comes_first_and_equal_settings_are_left_out() {
        let threads = |generation, prompt| Threads { generation, prompt, card: false };
        assert_eq!(candidates(14, 28), [threads(14, 28), threads(14, 14), threads(7, 28)]);
        assert_eq!(candidates(3, 3), [threads(3, 3), threads(2, 3)]);
        assert_eq!(candidates(1, 1), [threads(1, 1)]);
        assert_eq!(candidates(0, 0), []);
    }

    #[test]
    fn every_second_round_runs_backwards() {
        assert_eq!([order(3, 0), order(3, 1), order(3, 2)], [vec![0, 1, 2], vec![2, 1, 0], vec![0, 1, 2]]);
    }

    #[test]
    fn a_setting_must_save_time_in_every_round() {
        let better = [(10.0, 5.0), (8.0, 5.0)];
        assert_eq!(verdict(2, &rounds(&[better; 2])), Verdict::Unfinished);
        assert!(matches!(verdict(2, &rounds(&[better; 3])),
            Verdict::Better { setting: 1, least_saving } if (least_saving - 0.2).abs() < 1e-9));
        // One round without the saving is enough to keep the standard.
        assert_eq!(verdict(2, &rounds(&[better, better, [(10.0, 5.0), (9.6, 5.0)]])), Verdict::KeepStandard);
        // The computer got slower as a whole: compared within the round.
        assert!(matches!(verdict(2, &rounds(&[better, [(20.0, 9.0), (17.0, 9.0)], better])), Verdict::Better { setting: 1, .. }));
    }

    #[test]
    fn a_faster_new_question_does_not_pay_for_a_slower_repeated_one() {
        assert_eq!(verdict(2, &rounds(&[[(10.0, 5.0), (5.0, 5.3)]; 3])), Verdict::KeepStandard);
        assert!(matches!(verdict(2, &rounds(&[[(10.0, 5.0), (5.0, 5.2)]; 3])), Verdict::Better { .. }));
    }

    #[test]
    fn saving_uses_the_weakest_round_against_the_saved_setting() {
        let time = |cold| Some(Times { cold, warm: 1.0 });
        let mut rows = vec![vec![time(16.0), time(8.0), time(5.0)]; ROUNDS];
        rows[1][2] = time(7.0);
        assert_eq!(least_saving(&rows, 2, 1), Some(0.125));
        assert!(beats(&rows, 2, 1));
        assert_eq!(least_saving(&rows[..ROUNDS - 1], 2, 1), None);
        rows[1][1] = None;
        assert_eq!(least_saving(&rows, 2, 1), None);
        assert!(!beats(&rows, 2, 1));
        assert_eq!(least_saving(&rows, 3, 0), None);
    }

    #[test]
    fn the_largest_sure_saving_wins_and_a_gap_decides_nothing() {
        let one = |cold| Some(Times { cold, warm: 1.0 });
        let mut three = vec![vec![one(10.0), one(9.0), one(7.0)]; 3];
        assert!(matches!(verdict(3, &three), Verdict::Better { setting: 2, .. }));
        three[1][2] = None;
        assert_eq!(verdict(3, &three), Verdict::Unfinished);
        assert_eq!(verdict(0, &[]), Verdict::Unfinished);
    }

    #[test]
    fn every_phase_of_every_setting_needs_a_valid_time() {
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            for setting in 0..3 {
                for invalid in [Times { cold: bad, warm: 1.0 }, Times { cold: 1.0, warm: bad }] {
                    let one = |cold| Some(Times { cold, warm: 1.0 });
                    let mut data = vec![vec![one(10.0), one(8.0), one(11.0)]; ROUNDS];
                    data[1][setting] = Some(invalid);
                    assert_eq!(verdict(3, &data), Verdict::Unfinished);
                }
            }
        }
    }

    #[test]
    fn times_need_both_phases_and_a_positive_number() {
        let manifest = |cold: Value| json!({"results": {"cold": {"metrics": {"wall": {"median": cold}}},
            "warm": {"metrics": {"wall": {"median": 1.5}}}}});
        assert_eq!(Times::from_manifest(&manifest(json!(3.0))), Some(Times { cold: 3.0, warm: 1.5 }));
        for bad in [json!(0.0), json!(-1.0), json!(null)] {
            assert_eq!(Times::from_manifest(&manifest(bad)), None);
        }
    }
}
