//! Pairing codes (`SECURITY.md` §5.2, Q-003 2026-12-13, Q-016 2026-12-15).
//!
//! During pairing both devices show a short code the user compares. The code
//! is derived from the pairing session's TLS 1.3 exporter
//! (`export_keying_material`) and never transmitted: both sides see the same
//! bytes only when the session is the same one, so an active
//! man-in-the-middle — which necessarily runs two different sessions with
//! different transcripts — shows two different codes, and the human
//! comparison catches it (Q-016 answer (b)). The pairing TLS session records
//! the peer's certificate without trusting it; trust is stored only after
//! the human confirms.
//!
//! Characters are unambiguous (Crockford-style base 32: no `I`, `L`, `O`,
//! `U`) so the comparison is safe to do by eye across the mockup's
//! `XXX-XXX` display.

use getrandom::fill as fill_random;
use std::collections::HashMap;
use std::fmt;
use std::time::{Duration, SystemTime};

/// The RFC 5705 exporter label both sides pass to `export_keying_material`
/// (`SECURITY.md` §5.2). It namespaces the derived bytes to pairing, so no
/// other exporter user of the same session can obtain the code.
pub const EXPORTER_LABEL: &[u8] = b"EXPORTER-MigrateX-pairing-code";

/// Exporter output length before the code is drawn from its bytes; 32 bytes
/// over six base-32 characters leaves ample entropy for a by-eye comparison.
pub const EXPORTER_SECRET_LEN: usize = 32;

/// Number of characters in a pairing code (the `XXX-XXX` group form holds
/// six characters plus the dash).
pub const PAIRING_CODE_CHARS: usize = 6;

/// Compile-time invariants of the exporter constants: RFC 5705 labels are at
/// most 255 bytes, and the exported bytes must cover the whole code.
const _: () = {
    assert!(EXPORTER_LABEL.len() <= 255 && !EXPORTER_LABEL.is_empty());
    assert!(EXPORTER_SECRET_LEN >= PAIRING_CODE_CHARS);
};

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
    /// randomness; `getrandom` is the approved source). Standalone codes only:
    /// a pairing session derives its code with
    /// [`PairingCode::from_session_secret`] instead, so two independently
    /// drawn codes never have to match.
    pub fn generate() -> Result<Self, PairingCodeError> {
        let mut bytes = [0u8; PAIRING_CODE_CHARS];
        fill_random(&mut bytes).map_err(PairingCodeError::Random)?;
        Ok(Self::encode(&bytes))
    }

    /// Derives the code from the pairing session's exporter bytes (Q-016
    /// answer (b)). Both sides of one TLS session export the same bytes and
    /// both sides of a relayed session pair export different ones, so the
    /// human comparison authenticates the session itself.
    pub fn from_session_secret(secret: &[u8]) -> Self {
        assert!(
            secret.len() >= PAIRING_CODE_CHARS,
            "the exporter output must cover the code"
        );
        Self::encode(&secret[..PAIRING_CODE_CHARS])
    }

    /// One byte per character, modulo 32: no bias, since 256 is a multiple
    /// of the alphabet length.
    fn encode(bytes: &[u8]) -> Self {
        let mut code = [0u8; PAIRING_CODE_CHARS];
        for (slot, byte) in code.iter_mut().zip(bytes) {
            *slot = ALPHABET[(*byte as usize) % ALPHABET.len()];
        }
        Self(code)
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

/// Why an attempt was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttemptLimitError {
    /// `max` or `window` was zero: such a limit would refuse every attempt.
    InvalidConfiguration,
    /// The peer used every attempt of the window (`SECURITY.md` §5.2).
    TooManyAttempts,
}

impl fmt::Display for AttemptLimitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfiguration => {
                write!(f, "an attempt limit needs a positive count and window")
            }
            Self::TooManyAttempts => {
                write!(f, "the peer used every pairing attempt of its window")
            }
        }
    }
}

impl std::error::Error for AttemptLimitError {}

/// Throttles repeated pairing attempts per peer address during the pairing
/// window (Q-016 answer (b)). The code is derived from the session, never
/// typed in, so nothing can be guessed: the limit guards the listener against
/// a peer that floods it with sessions, and every address spends its own
/// allowance. Times are passed in, so the caller's clock — and the tests —
/// own the window.
#[derive(Debug)]
pub struct AttemptLimit {
    max: u32,
    window: Duration,
    attempts: HashMap<String, Vec<SystemTime>>,
}

impl AttemptLimit {
    pub fn new(max: u32, window: Duration) -> Result<Self, AttemptLimitError> {
        if max == 0 || window.is_zero() {
            return Err(AttemptLimitError::InvalidConfiguration);
        }
        Ok(Self {
            max,
            window,
            attempts: HashMap::new(),
        })
    }

    /// Counts one attempt by `peer`, or refuses it when its allowance for the
    /// window ending at `now` is spent.
    pub fn record(&mut self, peer: &str, now: SystemTime) -> Result<(), AttemptLimitError> {
        let window_start = now.checked_sub(self.window);
        let inside = |at: &SystemTime| match window_start {
            // `now - window`, so an attempt exactly a window old has expired.
            Some(start) => *at > start,
            None => true,
        };
        // Forget peers that stopped attempting, so the map stays bounded by
        // the addresses active within the window.
        self.attempts.retain(|_, times| {
            times.retain(inside);
            !times.is_empty()
        });
        let times = self.attempts.entry(peer.to_owned()).or_default();
        if times.len() >= self.max as usize {
            return Err(AttemptLimitError::TooManyAttempts);
        }
        times.push(now);
        Ok(())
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

    #[test]
    fn a_session_secret_yields_one_stable_code() {
        let secret = [0u8; EXPORTER_SECRET_LEN];
        let a = PairingCode::from_session_secret(&secret);
        let b = PairingCode::from_session_secret(&secret);
        assert_eq!(a, b, "the same session secret derives the same code");
        // One flipped bit in the code bytes must change the code.
        let mut other = secret;
        other[0] ^= 0x01;
        assert_ne!(a, PairingCode::from_session_secret(&other));
        assert!(a.as_str().bytes().all(|b| ALPHABET.contains(&b)));
    }

    #[test]
    fn attempt_limit_allows_its_allowance_then_refuses() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
        let mut limit = AttemptLimit::new(3, Duration::from_secs(60)).expect("limit");
        for _ in 0..3 {
            limit
                .record("192.0.2.10:5000", start)
                .expect("inside allowance");
        }
        assert_eq!(
            limit.record("192.0.2.10:5000", start),
            Err(AttemptLimitError::TooManyAttempts)
        );
        // Another address has its own allowance.
        limit
            .record("192.0.2.11:5000", start)
            .expect("other peer spends its own");
        // A full window later the old attempts have expired.
        let later = start + Duration::from_secs(60);
        for _ in 0..3 {
            limit
                .record("192.0.2.10:5000", later)
                .expect("window has passed");
        }
        assert_eq!(
            limit.record("192.0.2.10:5000", later),
            Err(AttemptLimitError::TooManyAttempts)
        );
    }

    #[test]
    fn attempt_limit_rejects_a_degenerate_configuration() {
        assert_eq!(
            AttemptLimit::new(0, Duration::from_secs(1)).err(),
            Some(AttemptLimitError::InvalidConfiguration)
        );
        assert_eq!(
            AttemptLimit::new(1, Duration::ZERO).err(),
            Some(AttemptLimitError::InvalidConfiguration)
        );
    }
}
