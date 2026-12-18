use std::fmt;

/// The short prefix that identifies a project and its test cases, such as
/// `WEB` in `WEB-T42`. Same shape as a Jira project key so the two can match:
/// 2 to 10 characters, uppercase letters and digits, starting with a letter.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProjectKey(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ProjectKeyError {
    #[error("project key must have between 2 and 10 characters")]
    Length,
    #[error("project key must start with a letter")]
    LeadingCharacter,
    #[error("project key may only contain letters A-Z and digits")]
    InvalidCharacter,
}

impl ProjectKey {
    pub const MIN_LEN: usize = 2;
    pub const MAX_LEN: usize = 10;

    /// Parses user input, accepting lowercase and surrounding whitespace.
    pub fn parse(input: &str) -> Result<Self, ProjectKeyError> {
        let key = input.trim().to_ascii_uppercase();

        if !(Self::MIN_LEN..=Self::MAX_LEN).contains(&key.chars().count()) {
            return Err(ProjectKeyError::Length);
        }
        if !key.starts_with(|c: char| c.is_ascii_uppercase()) {
            return Err(ProjectKeyError::LeadingCharacter);
        }
        if !key
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        {
            return Err(ProjectKeyError::InvalidCharacter);
        }

        Ok(Self(key))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ProjectKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::{ProjectKey, ProjectKeyError};

    #[test]
    fn normalizes_case_and_whitespace() {
        assert_eq!(
            ProjectKey::parse(" web ").map(|k| k.to_string()),
            Ok("WEB".into())
        );
    }

    #[test]
    fn accepts_digits_after_the_first_letter() {
        assert!(ProjectKey::parse("API2").is_ok());
    }

    #[test]
    fn rejects_keys_outside_the_length_bounds() {
        assert_eq!(ProjectKey::parse("A"), Err(ProjectKeyError::Length));
        assert_eq!(
            ProjectKey::parse("ABCDEFGHIJK"),
            Err(ProjectKeyError::Length)
        );
    }

    #[test]
    fn rejects_a_leading_digit() {
        assert_eq!(
            ProjectKey::parse("2FA"),
            Err(ProjectKeyError::LeadingCharacter)
        );
    }

    #[test]
    fn rejects_punctuation_and_non_ascii() {
        assert_eq!(
            ProjectKey::parse("QA-1"),
            Err(ProjectKeyError::InvalidCharacter)
        );
        assert_eq!(
            ProjectKey::parse("AÇÃO"),
            Err(ProjectKeyError::InvalidCharacter)
        );
    }
}
