//! Argon2id password hashing.
//!
//! Hashing is deliberately expensive (tens of milliseconds of CPU and several
//! megabytes of memory), so it runs on Tokio's blocking pool. Doing it inline
//! would stall an async worker thread and every other request scheduled on it.

use std::sync::LazyLock;

use anyhow::{Context, Result, anyhow};
use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};

pub const MIN_LENGTH: u64 = 10;
pub const MAX_LENGTH: u64 = 128;

/// Hashes a password into a self-describing PHC string with a random salt.
pub async fn hash(password: String) -> Result<String> {
    tokio::task::spawn_blocking(move || hash_blocking(&password))
        .await
        .context("password hashing task panicked")?
}

/// Checks `password` against a stored PHC string.
pub async fn verify(password: String, stored_hash: String) -> Result<bool> {
    tokio::task::spawn_blocking(move || verify_blocking(&password, &stored_hash))
        .await
        .context("password verification task panicked")?
}

/// Burns the same CPU time as a real verification. Called when the email is
/// unknown so that response time does not reveal which accounts exist.
pub async fn verify_dummy(password: String) {
    let _ = verify(password, DUMMY_HASH.clone()).await;
}

static DUMMY_HASH: LazyLock<String> =
    LazyLock::new(|| hash_blocking("qa-hub-dummy-password").unwrap_or_default());

fn hash_blocking(password: &str) -> Result<String> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|e| anyhow!("failed to hash password: {e}"))
}

fn verify_blocking(password: &str, stored_hash: &str) -> Result<bool> {
    let parsed = PasswordHash::new(stored_hash)
        .map_err(|e| anyhow!("stored password hash is malformed: {e}"))?;
    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok())
}

#[cfg(test)]
mod tests {
    use super::{hash, verify};

    #[tokio::test]
    async fn verifies_the_right_password_and_rejects_the_wrong_one() -> anyhow::Result<()> {
        let stored = hash("correct horse battery".into()).await?;
        assert!(verify("correct horse battery".into(), stored.clone()).await?);
        assert!(!verify("incorrect horse battery".into(), stored).await?);
        Ok(())
    }

    #[tokio::test]
    async fn salts_make_equal_passwords_hash_differently() -> anyhow::Result<()> {
        let first = hash("same password".into()).await?;
        let second = hash("same password".into()).await?;
        assert_ne!(first, second);
        assert!(first.starts_with("$argon2id$"));
        Ok(())
    }

    #[tokio::test]
    async fn a_malformed_stored_hash_is_an_error_not_a_match() {
        assert!(
            verify("anything".into(), "not-a-phc-string".into())
                .await
                .is_err()
        );
    }
}
