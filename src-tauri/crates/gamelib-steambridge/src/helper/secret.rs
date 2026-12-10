//! The per-spawn secret (T-96-02, `helperSpawn.ts` `randomBytes(32)`): 32 bytes from the OS RNG, rendered as
//! 64 lowercase hex characters. It reaches the helper through the env ([`super::protocol::BRIDGE_SECRET_ENV`])
//! and the shim through `gamelib_bridge.cfg`, never argv and never a log line.
//!
//! [`Secret`] has no `Debug` and no `Display`, so it cannot be formatted into a log line by accident. A
//! failed RNG is an error word, never a weak fallback.

use super::protocol::BRIDGE_SECRET_HEX_LEN;

/// The bytes of entropy in a secret.
const SECRET_BYTES: usize = BRIDGE_SECRET_HEX_LEN / 2;

/// A per-spawn secret: 64 lowercase hex characters. Deliberately formattable by no trait.
pub struct Secret(String);

impl Secret {
    /// The 64 hex characters, for the env var, the cfg file and the HELLO frame.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The hex for `gamelib_bridge.cfg` (96.2-02, T-96-34): the one accessor the cfg writer uses, so the launch
    /// secret reaches the file from a helper-minted [`Secret`] and never from a free string.
    pub(crate) fn for_cfg(&self) -> &str {
        &self.0
    }
}

/// Why a secret could not be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretError {
    /// The OS RNG failed.
    NoRng,
}

impl SecretError {
    /// The fixed error word (never a path or message, T-28-04).
    pub fn word(self) -> &'static str {
        match self {
            SecretError::NoRng => "helper:no-rng",
        }
    }
}

/// A fresh secret from the OS RNG.
pub fn new_secret() -> Result<Secret, SecretError> {
    let mut bytes = [0u8; SECRET_BYTES];
    getrandom::getrandom(&mut bytes).map_err(|_| SecretError::NoRng)?;
    let mut hex = String::with_capacity(BRIDGE_SECRET_HEX_LEN);
    for b in bytes {
        hex.push(char::from_digit(u32::from(b >> 4), 16).unwrap_or('0'));
        hex.push(char::from_digit(u32::from(b & 0x0f), 16).unwrap_or('0'));
    }
    Ok(Secret(hex))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_64_lowercase_hex_characters() {
        let s = new_secret().unwrap();
        assert_eq!(s.as_str().len(), 64);
        assert!(s
            .as_str()
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
    }

    #[test]
    fn two_secrets_differ() {
        let a = new_secret().unwrap();
        let b = new_secret().unwrap();
        assert_ne!(a.as_str(), b.as_str());
    }

    #[test]
    fn a_secret_encodes_into_a_hello_frame() {
        let s = new_secret().unwrap();
        assert!(super::super::protocol::encode_hello(1, s.as_str(), None).is_ok());
    }

    #[test]
    fn the_cfg_accessor_yields_the_same_hex() {
        let s = new_secret().unwrap();
        assert_eq!(s.for_cfg(), s.as_str());
    }

    #[test]
    fn the_error_word_is_fixed() {
        assert_eq!(SecretError::NoRng.word(), "helper:no-rng");
    }
}
