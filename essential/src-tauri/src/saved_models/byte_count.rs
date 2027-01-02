use crate::native_text::Texts;

impl Texts {
    /// Match the interface's Intl.NumberFormat grouping without rounding file sizes.
    pub(crate) fn byte_count(&self, bytes: u64) -> String {
        let mut digits = bytes.to_string();
        if bytes < 1000
            || (bytes < 10_000
                && matches!(
                    self.language,
                    "bg" | "es" | "et" | "hu" | "it" | "lv" | "pl" | "sl"
                ))
        {
            return digits;
        }
        let separator = match self.language {
            "en" | "ga" | "mt" => ',',
            "da" | "de" | "el" | "es" | "hr" | "it" | "nl" | "pt" | "ro" | "sl" => '.',
            "fr" => '\u{202f}',
            _ => '\u{a0}',
        };
        let mut index = digits.len();
        while index > 3 {
            index -= 3;
            digits.insert(index, separator);
        }
        digits
    }
}

#[cfg(test)]
mod tests {
    use crate::native_text::texts;

    #[test]
    fn exact_sizes_follow_the_selected_language_even_at_group_boundaries() {
        assert_eq!(texts("nl").byte_count(0), "0");
        assert_eq!(texts("nl").byte_count(1000), "1.000");
        assert_eq!(texts("es").byte_count(9999), "9999");
        assert_eq!(texts("es").byte_count(10_000), "10.000");
        assert_eq!(texts("pl").byte_count(10_000), "10\u{a0}000");
        assert_eq!(texts("fr").byte_count(1_234_567), "1\u{202f}234\u{202f}567");
        assert_eq!(
            texts("unknown").byte_count(u64::MAX),
            "18,446,744,073,709,551,615"
        );
    }
}
