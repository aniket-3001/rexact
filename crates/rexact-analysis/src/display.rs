//! Showing strings safely (NFR-U05): escaped text plus code points.

use rexact_core::Alphabet;

/// A string of symbols together with the alphabet it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Witness {
    /// The symbols (code points, UTF-16 units or bytes).
    pub symbols: Vec<u32>,
    /// Alphabet mode the symbols belong to.
    pub alphabet: Alphabet,
}

impl Witness {
    /// Wrap symbols.
    pub fn new(symbols: Vec<u32>, alphabet: Alphabet) -> Self {
        Self { symbols, alphabet }
    }

    /// Escaped, quoted form that can be pasted into most languages.
    pub fn escaped(&self) -> String {
        let mut out = String::from("\"");
        let mut i = 0;
        while i < self.symbols.len() {
            let c = self.symbols[i];
            // Join valid UTF-16 surrogate pairs for display.
            let c = if self.alphabet == Alphabet::Utf16
                && (0xD800..0xDC00).contains(&c)
                && self
                    .symbols
                    .get(i + 1)
                    .is_some_and(|d| (0xDC00..0xE000).contains(d))
            {
                i += 1;
                0x10000 + ((c - 0xD800) << 10) + (self.symbols[i] - 0xDC00)
            } else {
                c
            };
            i += 1;
            match c {
                0x22 => out.push_str("\\\""),
                0x5C => out.push_str("\\\\"),
                0x0A => out.push_str("\\n"),
                0x0D => out.push_str("\\r"),
                0x09 => out.push_str("\\t"),
                0x20..=0x7E => out.push(c as u8 as char),
                _ => out.push_str(&format!("\\u{{{c:X}}}")),
            }
        }
        out.push('"');
        out
    }

    /// `U+0061 U+0062 ...` (or `0x61 ...` for bytes).
    pub fn code_points(&self) -> String {
        if self.symbols.is_empty() {
            return "(empty string)".to_string();
        }
        let prefix = if self.alphabet == Alphabet::Bytes {
            "0x"
        } else {
            "U+"
        };
        let width = if self.alphabet == Alphabet::Bytes {
            2
        } else {
            4
        };
        self.symbols
            .iter()
            .map(|c| format!("{prefix}{c:0width$X}"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Number of symbols.
    pub fn len(&self) -> usize {
        self.symbols.len()
    }

    /// True for the empty string.
    pub fn is_empty(&self) -> bool {
        self.symbols.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_controls_quotes_and_non_ascii() {
        let w = Witness::new(
            vec![0x61, 0x0A, 0x22, 0x5C, 0xE9, 0x1F600],
            Alphabet::Unicode,
        );
        assert_eq!(w.escaped(), "\"a\\n\\\"\\\\\\u{E9}\\u{1F600}\"");
        assert_eq!(
            w.code_points(),
            "U+0061 U+000A U+0022 U+005C U+00E9 U+1F600"
        );
    }

    #[test]
    fn utf16_pairs_are_joined_and_lone_surrogates_kept() {
        let w = Witness::new(vec![0xD83D, 0xDE00, 0xD800], Alphabet::Utf16);
        assert_eq!(w.escaped(), "\"\\u{1F600}\\u{D800}\"");
        assert_eq!(Witness::new(vec![], Alphabet::Unicode).escaped(), "\"\"");
    }

    #[test]
    fn bytes_use_hex() {
        assert_eq!(
            Witness::new(vec![0x61, 0xFF], Alphabet::Bytes).code_points(),
            "0x61 0xFF"
        );
    }
}
