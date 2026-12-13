//! Pairing codes (`SECURITY.md` §5.2, Q-003, 2026-12-13).
//!
//! During pairing both devices show a short code the user compares. The code
//! authenticates the very first session between two unpaired devices: both
//! sides derive it from fresh CSPRNG bytes and display it; the user checks
//! the two screens match. The session carrying the certificates runs over
//! TLS, so the code only has to defeat a casual "wrong device" mix-up during
//! the pairing window, not an active network attacker guessing offline — the
//! attempt limit for that threat model lands with the transport slice.
//!
//! Characters are unambiguous (Crockford-style base 32: no `I`, `L`, `O`,
//! `U`) so the comparison is safe to do by eye across the mockup's
//! `XXX-XXX` display.

use getrandom::fill as fill_random;
use std::fmt;

/// Number of characters in a pairing code (the `XXX-XXX` group form holds
/// six characters plus the dash).
pub const PAIRING_CODE_CHARS: usize = 6;

/// The dash position in the display form.
const DASH_AT: usize = 3;

/// Crockford-style base-32 alphabet, exactly 32 characters: digits `0-9`
/// and uppercase letters minus `I`, `L`, `O`, `U`. One random byte maps
/// onto one character with no modulo bias, and no character in the set
/// looks like another one in the set (`I`/`1`, `L`/`1`, `O`/`0` are all
/// excluded), so the by-eye comparison stays safe.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

#[derive(Debug)]
pub enum PairingCodeError {
    /// The OS random source failed.
    Random(getrandom::Error),
}

impl fmt::Display for PairingCodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Random(e) => write!(f, "the OS random source failed: {e}"),
        }
    }
}

impl std::error::Error for PairingCodeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Random(e) => Some(e),
        }
    }
}

/// A generated pairing code, held in its raw six-character form.
///
/// Display it with [`PairingCode::display_form`]; compare with
/// [`PairingCode::matches`], which is constant-time.
#[derive(Clone, PartialEq, Eq)]
pub struct PairingCode([u8; PAIRING_CODE_CHARS]);

impl PairingCode {
    /// Draws a fresh code from the OS CSPRNG (`SECURITY.md` §6.4: no custom
    /// randomness; `getrandom` is the approved source).
    pub fn generate() -> Result<Self, PairingCodeError> {
        let mut bytes = [0u8; PAIRING_CODE_CHARS];
        fill_random(&mut bytes).map_err(PairingCodeError::Random)?;
        let mut code = [0u8; PAIRING_CODE_CHARS];
        for (slot, byte) in code.iter_mut().zip(bytes) {
            *slot = ALPHABET[(byte as usize) % ALPHABET.len()];
        }
        Ok(Self(code))
    }

    /// Parses a code the user compared or typed back: case-insensitive, the
    /// dash and other separators are ignored.
    pub fn parse(text: &str) -> Option<Self> {
        let filtered: Vec<u8> = text
            .bytes()
            .filter(|b| b.is_ascii_alphanumeric())
            .map(|b| b.to_ascii_uppercase())
            .collect();
        if filtered.len() != PAIRING_CODE_CHARS {
            return None;
        }
        let mut code = [0u8; PAIRING_CODE_CHARS];
        code.copy_from_slice(&filtered);
        if code.iter().any(|b| !ALPHABET.contains(b)) {
            return None;
        }
        Some(Self(code))
    }

    pub fn as_str(&self) -> &str {
        // The code bytes were drawn from an ASCII alphabet.
        std::str::from_utf8(&self.0).expect("code alphabet is ASCII")
    }

    /// The `XXX-XXX` display form the mockups show.
    pub fn display_form(&self) -> String {
        let s = self.as_str();
        format!("{}-{}", &s[..DASH_AT], &s[DASH_AT..])
    }

    /// Constant-time comparison against the other device's code, tolerant of
    /// the same input shapes as [`PairingCode::parse`].
    pub fn matches(&self, other: &str) -> bool {
        let Some(other) = Self::parse(other) else {
            return false;
        };
        let mut diff = 0u8;
        for (a, b) in self.0.iter().zip(other.0.iter()) {
            diff |= a ^ b;
        }
        diff == 0
    }
}

impl std::fmt::Debug for PairingCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Not secret forever, but codes belong to logs only as facts, never
        // payloads (`SECURITY.md` §15): show the display form only.
        write!(f, "PairingCode({})", self.display_form())
    }
}

impl std::fmt::Display for PairingCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.display_form())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn generated_codes_use_the_unambiguous_alphabet() {
        for _ in 0..64 {
            let code = PairingCode::generate().expect("code");
            assert_eq!(code.as_str().len(), PAIRING_CODE_CHARS);
            assert!(code.as_str().bytes().all(|b| ALPHABET.contains(&b)));
            let display = code.display_form();
            assert_eq!(display.len(), PAIRING_CODE_CHARS + 1);
            assert_eq!(display.as_bytes()[DASH_AT], b'-');
            assert!(!display.contains('I'));
            assert!(!display.contains('L'));
            assert!(!display.contains('O'));
            assert!(!display.contains('U'));
        }
    }

    #[test]
    fn consecutive_generations_differ_in_practice() {
        // 32^6 ≈ 1e9 codes; 64 draws colliding pairwise would be astronomically
        // unlikely and would indicate a broken RNG.
        let codes: HashSet<String> = (0..64)
            .map(|_| PairingCode::generate().expect("code").as_str().to_owned())
            .collect();
        assert_eq!(codes.len(), 64);
    }

    #[test]
    fn matching_accepts_the_display_form_case_and_separators() {
        let code = PairingCode::generate().expect("code");
        let display = code.display_form();
        assert!(code.matches(&display));
        assert!(code.matches(&display.replace('-', " ")));
        assert!(code.matches(&code.as_str().to_ascii_lowercase()));
        // The dash is a separator: removing it leaves the same six characters.
        assert!(code.matches(&display.replace('-', "")));
    }

    #[test]
    fn matching_rejects_other_codes() {
        let a = PairingCode::generate().expect("a");
        let mut b = PairingCode::generate().expect("b");
        while b == a {
            b = PairingCode::generate().expect("b");
        }
        assert!(!a.matches(b.as_str()));
        assert!(!a.matches(b.display_form().as_str()));
        // One character off must not match.
        let mut one_off = a.as_str().to_owned();
        let idx = one_off
            .find(|c: char| c != ALPHABET[31] as char)
            .unwrap_or(0);
        one_off.replace_range(idx..idx + 1, "Z");
        if one_off != a.as_str() {
            assert!(!a.matches(&one_off));
        }
    }

    #[test]
    fn parse_rejects_bad_shapes_and_chars() {
        assert!(PairingCode::parse("").is_none());
        assert!(PairingCode::parse("ABC-DE").is_none()); // five chars
        assert!(PairingCode::parse("ABC-DEF0").is_none()); // seven chars
        assert!(PairingCode::parse("ABC-DEO").is_none()); // `O` not in alphabet
        assert!(PairingCode::parse("ABC-DEU").is_none()); // `U` not in alphabet
        let parsed = PairingCode::parse("abc-def").expect("parses");
        assert_eq!(parsed.as_str(), "ABCDEF");
        let with_zero = PairingCode::parse("ABC-DE0").expect("`0` is in the alphabet");
        assert_eq!(with_zero.as_str(), "ABCDE0");
        // Separators are stripped wherever they appear, so stray dashes and
        // spaces still resolve to the six characters.
        let stray = PairingCode::parse("ABC-DEF-").expect("stray dash is stripped");
        assert_eq!(stray.as_str(), "ABCDEF");
    }

    #[test]
    fn parse_rejects_ambiguous_lookalikes_not_in_alphabet() {
        // `I`, `L`, `O` and `U` are excluded from generation and from parse.
        for bad in ['I', 'L', 'O', 'U'] {
            let text = format!("AB{}-DEF", bad);
            assert!(PairingCode::parse(&text).is_none(), "char {bad}");
        }
    }

    #[test]
    fn debug_and_display_show_only_the_display_form() {
        let code = PairingCode::generate().expect("code");
        assert_eq!(
            format!("{code:?}"),
            format!("PairingCode({})", code.display_form())
        );
        assert_eq!(format!("{code}"), code.display_form());
    }
}
