//! The maximum time of one reference measurement, on every platform: the
//! interface offers it everywhere, the measurement itself runs on Linux.

/// The user's maximum time for one reference measurement (owner decision of
/// 2026-12-17). It is a limit, not a duration: the run ends as soon as its
/// repetitions are done. Separate from Python's session presets
/// (`research_session.py` `DEFAULT_MINUTES`: 10 to 1440 minutes for a whole session).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TimeLimit {
    Quick,
    Standard,
    Extended,
    Manual(u32),
}

impl TimeLimit {
    pub const PRESETS: [Self; 3] = [Self::Quick, Self::Standard, Self::Extended];
    /// Manual minutes, 1 to 1440 (one day): a bound chosen by the integrator,
    /// pending owner confirmation; it equals Python's longest session budget.
    pub const MANUAL_MINUTES: std::ops::RangeInclusive<u32> = 1..=1440;
    /// shortcut: recommended without a speed model (none is calibrated yet);
    /// derive it from hardware, model and backend once physical runs exist.
    pub const RECOMMENDED: Self = Self::Standard;

    /// The choice as the interface names it; `minutes` only for `manual`.
    pub fn parse(name: &str, minutes: Option<u32>) -> Option<Self> {
        match (name, minutes) {
            ("quick", None) => Some(Self::Quick),
            ("standard", None) => Some(Self::Standard),
            ("extended", None) => Some(Self::Extended),
            ("manual", Some(minutes)) if Self::MANUAL_MINUTES.contains(&minutes) => Some(Self::Manual(minutes)),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Quick => "quick",
            Self::Standard => "standard",
            Self::Extended => "extended",
            Self::Manual(_) => "manual",
        }
    }

    pub fn deadline(self) -> std::time::Duration {
        std::time::Duration::from_secs(u64::from(self.minutes()) * 60)
    }

    pub fn minutes(self) -> u32 {
        match self {
            Self::Quick => 5,
            Self::Standard => 10,
            Self::Extended => 30,
            Self::Manual(minutes) => minutes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_limit_is_one_of_the_presets_or_bounded_manual_minutes() {
        assert_eq!(TimeLimit::PRESETS.map(TimeLimit::minutes), [5, 10, 30]);
        for limit in TimeLimit::PRESETS {
            assert_eq!(TimeLimit::parse(limit.name(), None), Some(limit));
            assert_eq!(TimeLimit::parse(limit.name(), Some(10)), None);
        }
        assert_eq!(TimeLimit::Standard.deadline().as_secs(), 600);
        assert_eq!(TimeLimit::parse("manual", Some(1)), Some(TimeLimit::Manual(1)));
        assert_eq!(TimeLimit::parse("manual", Some(1440)), Some(TimeLimit::Manual(1440)));
        for bad in [("manual", None), ("manual", Some(0)), ("manual", Some(1441)), ("long", None), ("", None)] {
            assert_eq!(TimeLimit::parse(bad.0, bad.1), None, "{bad:?}");
        }
    }
}
