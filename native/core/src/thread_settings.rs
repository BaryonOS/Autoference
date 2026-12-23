//! Which thread counts to compare for one model on one computer, and whether
//! another one is clearly faster than the standard. Only thread counts
//! and the use of the graphics card differ:
//! model, context, KV precision and batch sizes stay as they are, so a faster
//! answer never comes from a smaller model, a shorter context or lower
//! precision. No process, path or stored state.
use serde_json::Value;

/// Rounds before a setting can be called better. Each round measures every
/// setting once.
pub const ROUNDS: usize = 3;
/// The share of time a setting must save in every round. An engineering
/// margin, not a statistical bound.
pub const MARGIN: f64 = 0.05;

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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    /// Not every setting was measured in every round.
    Unfinished,
    /// No other setting was clearly faster.
    KeepStandard,
    /// This setting saved at least `least_saving` of the time in every round.
    Better { setting: usize, least_saving: f64 },
}

/// `rounds[r][s]` is what setting `s` took in round `r`. A setting is better
/// only when it beats the standard of the same round by `MARGIN` on a new
/// question in every round, and is never slower than it by `MARGIN` on a
/// repeated one.
pub fn verdict(settings: usize, rounds: &[Vec<Option<Times>>]) -> Verdict {
    let complete: Option<Vec<Vec<Times>>> = rounds.iter()
        .map(|round| round.iter().copied().collect::<Option<Vec<_>>>().filter(|round| round.len() == settings))
        .collect();
    let Some(rounds) = complete.filter(|rounds| settings > 0 && rounds.len() >= ROUNDS) else {
        return Verdict::Unfinished;
    };
    let mut best = Verdict::KeepStandard;
    let mut most = 0.0;
    for setting in 1..settings {
        let least = rounds.iter().map(|round| 1.0 - round[setting].cold / round[0].cold).fold(f64::INFINITY, f64::min);
        let slower = rounds.iter().any(|round| round[setting].warm > round[0].warm * (1.0 + MARGIN));
        if least >= MARGIN && !slower && least > most {
            most = least;
            best = Verdict::Better { setting, least_saving: least };
        }
    }
    best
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
    fn the_largest_sure_saving_wins_and_a_gap_decides_nothing() {
        let one = |cold| Some(Times { cold, warm: 1.0 });
        let mut three = vec![vec![one(10.0), one(9.0), one(7.0)]; 3];
        assert!(matches!(verdict(3, &three), Verdict::Better { setting: 2, .. }));
        three[1][2] = None;
        assert_eq!(verdict(3, &three), Verdict::Unfinished);
        assert_eq!(verdict(0, &[]), Verdict::Unfinished);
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
