//! Explicitly declared preferences, never observed behavior or research evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Requirements {
    pub task: &'static str,
    pub language: &'static str,
    pub priority: &'static str,
    pub modality: &'static str,
    pub storage: &'static str,
    pub responsiveness: &'static str,
}
pub const FIELDS: [&str; 6] = ["task", "language", "priority", "modality", "storage", "responsiveness"];

fn allowed(value: &str, values: &[&'static str]) -> Option<&'static str> {
    values.iter().copied().find(|candidate| *candidate == value)
}

impl Requirements {
    pub fn parse(fields: [&str; 6]) -> Option<Self> {
        Some(Self {
            task: allowed(fields[0], &["general", "writing", "coding", "study", "analysis"])?,
            language: allowed(fields[1], &["en", "nl", "multilingual"])?,
            priority: allowed(fields[2], &["speed", "balanced", "quality"])?,
            modality: allowed(fields[3], &["text", "vision", "voice"])?,
            storage: allowed(fields[4], &["5", "15", "30", "60", "120"])?,
            responsiveness: allowed(fields[5], &["high", "balanced", "dedicated"])?,
        })
    }

    pub fn fields(&self) -> [&'static str; 6] {
        [self.task, self.language, self.priority, self.modality, self.storage, self.responsiveness]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_closed_preferences_without_free_text() {
        let fields = ["coding", "nl", "quality", "text", "30", "high"];
        assert_eq!(Requirements::parse(fields).unwrap().fields(), fields);
        for i in 0..fields.len() {
            let mut bad = fields;
            bad[i] = "unknown";
            assert!(Requirements::parse(bad).is_none());
        }
    }
}
