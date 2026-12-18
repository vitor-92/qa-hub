//! Encryption of integration secrets (API tokens) at rest.
//!
//! AES-256-GCM with a random 96-bit nonce per encryption. The stored blob is
//! `key version (1 byte) || nonce (12 bytes) || ciphertext and tag`. The
//! associated data binds a blob to its row (connection id and workspace id),
//! so a ciphertext copied into another row, or another workspace, does not
//! decrypt. See ADR 0010.
//!
//! Keys come from the environment:
//!
//! - `INTEGRATIONS_ENCRYPTION_KEY`: the current key, 32 bytes in base64,
//!   optionally prefixed with its version (`2:BASE64`; version 1 without a
//!   prefix). New secrets are always encrypted with it.
//! - `INTEGRATIONS_ENCRYPTION_OLD_KEYS`: earlier keys as `version:BASE64`,
//!   comma-separated, used only to decrypt rows not yet re-encrypted.

use std::fmt;

use aes_gcm::{
    Aes256Gcm, Key, Nonce,
    aead::{Aead, AeadCore, KeyInit, OsRng, Payload},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use uuid::Uuid;

const NONCE_LEN: usize = 12;
const KEY_LEN: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CryptoError {
    #[error("the encryption key is not valid: {0}")]
    InvalidKey(String),
    #[error("the secret was encrypted with key version {0}, which is not configured")]
    UnknownKeyVersion(u8),
    #[error("the encrypted secret is malformed")]
    Malformed,
    /// Wrong key, wrong associated data or a modified ciphertext: GCM does
    /// not say which, and neither do we.
    #[error("the secret could not be decrypted")]
    Decrypt,
}

#[derive(Clone)]
struct VersionedKey {
    version: u8,
    cipher: Aes256Gcm,
}

/// The current key and any earlier ones. Its `Debug` output names versions
/// only, never key material.
#[derive(Clone)]
pub struct Keyring {
    current: VersionedKey,
    previous: Vec<VersionedKey>,
}

impl fmt::Debug for Keyring {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Keyring")
            .field("current_version", &self.current.version)
            .field(
                "previous_versions",
                &self.previous.iter().map(|k| k.version).collect::<Vec<_>>(),
            )
            .finish()
    }
}

/// `version:BASE64` or bare `BASE64` (version `default_version`).
fn parse_key(raw: &str, default_version: Option<u8>) -> Result<VersionedKey, CryptoError> {
    let raw = raw.trim();
    let (version, encoded) = match raw.split_once(':') {
        Some((version, encoded)) => (
            version
                .trim()
                .parse::<u8>()
                .map_err(|_| CryptoError::InvalidKey("the version must be 0 to 255".into()))?,
            encoded.trim(),
        ),
        None => (
            default_version.ok_or_else(|| {
                CryptoError::InvalidKey("old keys must be written as version:base64".into())
            })?,
            raw,
        ),
    };
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|_| CryptoError::InvalidKey("the key is not valid base64".into()))?;
    if bytes.len() != KEY_LEN {
        return Err(CryptoError::InvalidKey(format!(
            "the key must be {KEY_LEN} bytes, not {}",
            bytes.len()
        )));
    }
    let key = Key::<Aes256Gcm>::from_slice(&bytes);
    Ok(VersionedKey {
        version,
        cipher: Aes256Gcm::new(key),
    })
}

impl Keyring {
    /// A keyring with one key, for tests and tools.
    #[must_use]
    pub fn single(version: u8, key: &[u8; KEY_LEN]) -> Self {
        Self {
            current: VersionedKey {
                version,
                cipher: Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key)),
            },
            previous: Vec::new(),
        }
    }

    /// Parses the two environment values described in the module docs.
    pub fn from_env_values(current: &str, old: &str) -> Result<Self, CryptoError> {
        let current = parse_key(current, Some(1))?;
        let mut previous = Vec::new();
        for raw in old.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let key = parse_key(raw, None)?;
            if key.version == current.version
                || previous
                    .iter()
                    .any(|k: &VersionedKey| k.version == key.version)
            {
                return Err(CryptoError::InvalidKey(format!(
                    "key version {} is configured twice",
                    key.version
                )));
            }
            previous.push(key);
        }
        Ok(Self { current, previous })
    }

    /// The version new secrets are encrypted with.
    #[must_use]
    pub fn current_version(&self) -> u8 {
        self.current.version
    }

    /// Encrypts `plaintext` bound to `aad` with the current key.
    pub fn encrypt(&self, plaintext: &[u8], aad: &[u8]) -> Result<Vec<u8>, CryptoError> {
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
        let ciphertext = self
            .current
            .cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: plaintext,
                    aad,
                },
            )
            .map_err(|_| CryptoError::Decrypt)?;
        let mut blob = Vec::with_capacity(1 + NONCE_LEN + ciphertext.len());
        blob.push(self.current.version);
        blob.extend_from_slice(&nonce);
        blob.extend_from_slice(&ciphertext);
        Ok(blob)
    }

    /// Decrypts a blob made by [`Self::encrypt`] with any configured key.
    pub fn decrypt(&self, blob: &[u8], aad: &[u8]) -> Result<Vec<u8>, CryptoError> {
        // Version, nonce and at least the 16-byte tag.
        if blob.len() < 1 + NONCE_LEN + 16 {
            return Err(CryptoError::Malformed);
        }
        let version = blob[0];
        let key = std::iter::once(&self.current)
            .chain(self.previous.iter())
            .find(|k| k.version == version)
            .ok_or(CryptoError::UnknownKeyVersion(version))?;
        let nonce = Nonce::from_slice(&blob[1..=NONCE_LEN]);
        key.cipher
            .decrypt(
                nonce,
                Payload {
                    msg: &blob[1 + NONCE_LEN..],
                    aad,
                },
            )
            .map_err(|_| CryptoError::Decrypt)
    }
}

/// The associated data of a connection secret: its row and its workspace.
#[must_use]
pub fn connection_aad(connection_id: Uuid, workspace_id: Uuid) -> Vec<u8> {
    let mut aad = Vec::with_capacity(48);
    aad.extend_from_slice(b"qa-hub/connection/");
    aad.extend_from_slice(connection_id.as_bytes());
    aad.extend_from_slice(workspace_id.as_bytes());
    aad
}

/// The last four characters of a secret, the only part ever displayed.
#[must_use]
pub fn secret_hint(secret: &str) -> String {
    let chars: Vec<char> = secret.trim().chars().collect();
    if chars.len() < 12 {
        // Too short to reveal any of it safely.
        return String::new();
    }
    chars[chars.len() - 4..].iter().collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    const KEY_A: [u8; 32] = [7; 32];
    const KEY_B: [u8; 32] = [9; 32];

    fn aad() -> Vec<u8> {
        connection_aad(Uuid::from_u128(1), Uuid::from_u128(2))
    }

    #[test]
    fn round_trips() {
        let keyring = Keyring::single(1, &KEY_A);
        let blob = keyring.encrypt(b"ATATT-secret-token", &aad()).unwrap();
        assert_eq!(blob[0], 1);
        assert!(!blob.windows(6).any(|w| w == b"secret"), "plaintext leaked");
        assert_eq!(
            keyring.decrypt(&blob, &aad()).unwrap(),
            b"ATATT-secret-token"
        );
    }

    #[test]
    fn nonces_are_random() {
        let keyring = Keyring::single(1, &KEY_A);
        let a = keyring.encrypt(b"same", &aad()).unwrap();
        let b = keyring.encrypt(b"same", &aad()).unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn detects_tampering() {
        let keyring = Keyring::single(1, &KEY_A);
        let blob = keyring.encrypt(b"token", &aad()).unwrap();
        for index in 1..blob.len() {
            let mut tampered = blob.clone();
            tampered[index] ^= 0x01;
            assert_eq!(
                keyring.decrypt(&tampered, &aad()),
                Err(CryptoError::Decrypt),
                "byte {index}"
            );
        }
        assert_eq!(
            keyring.decrypt(&blob[..20], &aad()),
            Err(CryptoError::Malformed)
        );
    }

    #[test]
    fn refuses_another_rows_aad() {
        let keyring = Keyring::single(1, &KEY_A);
        let blob = keyring.encrypt(b"token", &aad()).unwrap();
        let other_row = connection_aad(Uuid::from_u128(3), Uuid::from_u128(2));
        let other_workspace = connection_aad(Uuid::from_u128(1), Uuid::from_u128(4));
        assert_eq!(
            keyring.decrypt(&blob, &other_row),
            Err(CryptoError::Decrypt)
        );
        assert_eq!(
            keyring.decrypt(&blob, &other_workspace),
            Err(CryptoError::Decrypt)
        );
    }

    #[test]
    fn refuses_the_wrong_key() {
        let blob = Keyring::single(1, &KEY_A)
            .encrypt(b"token", &aad())
            .unwrap();
        assert_eq!(
            Keyring::single(1, &KEY_B).decrypt(&blob, &aad()),
            Err(CryptoError::Decrypt)
        );
        assert_eq!(
            Keyring::single(2, &KEY_B).decrypt(&blob, &aad()),
            Err(CryptoError::UnknownKeyVersion(1))
        );
    }

    #[test]
    fn rotation_decrypts_with_old_keys_and_encrypts_with_the_new_one() {
        let a = STANDARD.encode(KEY_A);
        let b = STANDARD.encode(KEY_B);
        let old = Keyring::from_env_values(&a, "").unwrap();
        assert_eq!(old.current_version(), 1);
        let blob = old.encrypt(b"token", &aad()).unwrap();

        let rotated = Keyring::from_env_values(&format!("2:{b}"), &format!("1:{a}")).unwrap();
        assert_eq!(rotated.decrypt(&blob, &aad()).unwrap(), b"token");
        assert_eq!(rotated.encrypt(b"token", &aad()).unwrap()[0], 2);
    }

    #[test]
    fn parses_keys_strictly() {
        let a = STANDARD.encode(KEY_A);
        assert!(Keyring::from_env_values("not base64!", "").is_err());
        assert!(Keyring::from_env_values(&STANDARD.encode([1u8; 16]), "").is_err());
        assert!(Keyring::from_env_values(&format!("300:{a}"), "").is_err());
        // Old keys need an explicit version, and versions are unique.
        assert!(Keyring::from_env_values(&a, &a).is_err());
        assert!(Keyring::from_env_values(&a, &format!("1:{a}")).is_err());
    }

    #[test]
    fn debug_shows_no_key_material() {
        let keyring = Keyring::single(3, &KEY_A);
        let printed = format!("{keyring:?}");
        assert_eq!(
            printed,
            "Keyring { current_version: 3, previous_versions: [] }"
        );
    }

    #[test]
    fn hints_show_four_characters_of_long_secrets_only() {
        assert_eq!(secret_hint("ATATT3xFfGF0-abcd1234"), "1234");
        assert_eq!(secret_hint("short"), "");
    }
}
