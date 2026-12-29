use ed25519_dalek::{Signature, VerifyingKey};

use crate::UpdateError;

/// The owner's public key. The private one is a secret of the release
/// workflow, which this program never sees.
#[derive(Clone, Copy, Debug)]
pub struct PublicKey(VerifyingKey);

impl PublicKey {
    /// From the 32 bytes written as 64 hexadecimal digits.
    pub fn from_hex(text: &str) -> Option<Self> {
        let bytes = from_hex(text.trim())?;
        VerifyingKey::from_bytes(&bytes).ok().map(Self)
    }

    pub(crate) fn verify(&self, message: &[u8], signature: &[u8]) -> Result<(), UpdateError> {
        let signature = Signature::from_slice(signature).map_err(|_| UpdateError::Signature)?;
        self.0
            .verify_strict(message, &signature)
            .map_err(|_| UpdateError::Signature)
    }
}

/// 32 bytes, as of a key or a SHA-256.
pub(crate) fn from_hex(text: &str) -> Option<[u8; 32]> {
    let digits = text.as_bytes();
    if digits.len() != 64 || !digits.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let mut bytes = [0; 32];
    for (byte, pair) in bytes.iter_mut().zip(digits.chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(bytes)
}
