use sha2::{Digest, Sha256};

const TOKEN_BYTES: usize = 32;

/// A freshly minted session token. `plaintext` goes to the client exactly
/// once; only `hash` is persisted.
#[derive(Debug)]
pub struct NewSessionToken {
    pub plaintext: String,
    pub hash: Vec<u8>,
}

/// Generates 256 bits from a CSPRNG seeded by the operating system.
#[must_use]
pub fn generate() -> NewSessionToken {
    let mut bytes = [0u8; TOKEN_BYTES];
    rand::fill(&mut bytes);
    let plaintext = hex::encode(bytes);
    let hash = hash(&plaintext);
    NewSessionToken { plaintext, hash }
}

/// SHA-256 of a presented token, used as the lookup key. A fast hash is fine
/// here (unlike for passwords) because the token already has 256 bits of
/// entropy and cannot be guessed offline.
#[must_use]
pub fn hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

#[cfg(test)]
mod tests {
    use super::{generate, hash};

    #[test]
    fn tokens_are_unique_and_hex_encoded() {
        let (a, b) = (generate(), generate());
        assert_ne!(a.plaintext, b.plaintext);
        assert_eq!(a.plaintext.len(), 64);
        assert!(a.plaintext.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn stored_hash_matches_hash_of_plaintext_and_is_not_the_plaintext() {
        let token = generate();
        assert_eq!(token.hash, hash(&token.plaintext));
        assert_ne!(token.hash, token.plaintext.as_bytes());
        assert_eq!(token.hash.len(), 32);
    }
}
