//! Integrations with Atlassian (Jira, Confluence): stored states and the
//! pure rules around them, such as building JQL from what a user typed.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// A product QA Hub can connect a workspace to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "integration_kind", rename_all = "snake_case")]
pub enum IntegrationKind {
    /// Jira and Confluence on one Atlassian Cloud site.
    Atlassian,
}

/// The result of the last connection check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "integration_status", rename_all = "snake_case")]
pub enum ConnectionStatus {
    /// The last call with the stored credentials succeeded.
    Connected,
    /// The last check failed; `last_check_error` says why.
    Failing,
}

/// Why QA Hub created a Jira issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "jira_issue_purpose", rename_all = "snake_case")]
pub enum JiraIssuePurpose {
    /// A bug filed from a failed execution.
    Bug,
    /// A test case pushed to Jira.
    TestCase,
}

/// Jira's status categories, which color a status chip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum StatusCategory {
    ToDo,
    InProgress,
    Done,
    Unknown,
}

impl StatusCategory {
    /// From a `statusCategory.key`: `new`, `indeterminate` or `done`.
    #[must_use]
    pub fn from_key(key: &str) -> Self {
        match key {
            "new" => Self::ToDo,
            "indeterminate" => Self::InProgress,
            "done" => Self::Done,
            _ => Self::Unknown,
        }
    }
}

/// Whether `raw` is a Jira issue key such as `PAY-123`.
#[must_use]
pub fn is_issue_key(raw: &str) -> bool {
    let Some((project, number)) = raw.split_once('-') else {
        return false;
    };
    let mut chars = project.chars();
    chars.next().is_some_and(|c| c.is_ascii_uppercase())
        && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        && project.len() <= 30
        && !number.is_empty()
        && number.len() <= 10
        && number.bytes().all(|b| b.is_ascii_digit())
}

/// Whether `raw` is a Jira project key such as `PAY`.
#[must_use]
pub fn is_project_key(raw: &str) -> bool {
    let mut chars = raw.chars();
    raw.len() <= 30
        && chars.next().is_some_and(|c| c.is_ascii_uppercase())
        && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// A JQL string literal: double quotes, with `"` and `\` escaped.
#[must_use]
pub fn jql_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            // Control characters cannot appear in a JQL string.
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Search text for the `~` operator. Jira parses it with Lucene syntax, in
/// which `+ - & | ! ( ) { } [ ] ^ ~ * ? \ : "` and `/` are operators; they
/// add nothing to a word search and an unbalanced one fails the query, so
/// they become spaces. Returns `None` when no word is left.
#[must_use]
pub fn text_search_term(query: &str) -> Option<String> {
    const LUCENE: &[char] = &[
        '+', '-', '&', '|', '!', '(', ')', '{', '}', '[', ']', '^', '~', '*', '?', '\\', ':', '"',
        '/', '\'',
    ];
    let cleaned: String = query
        .chars()
        .map(|c| {
            if LUCENE.contains(&c) || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    if words.is_empty() {
        None
    } else {
        Some(words.join(" ").chars().take(200).collect())
    }
}

/// The JQL of the issue picker: the text against summaries, or the key when
/// it looks like one, optionally within one Jira project, newest first.
/// Returns `None` when the query has nothing to search for.
#[must_use]
pub fn picker_jql(query: &str, project_key: Option<&str>) -> Option<String> {
    let query = query.trim();
    let upper = query.to_ascii_uppercase();
    let mut terms = Vec::new();
    if let Some(text) = text_search_term(query) {
        terms.push(format!("summary ~ {}", jql_string(&text)));
    }
    if is_issue_key(&upper) {
        terms.push(format!("key = {}", jql_string(&upper)));
    }
    if terms.is_empty() {
        return None;
    }
    let clause = terms.join(" OR ");
    Some(match project_key.filter(|key| is_project_key(key)) {
        Some(key) => format!(
            "project = {} AND ({clause}) ORDER BY updated DESC",
            jql_string(key)
        ),
        None => format!("{clause} ORDER BY updated DESC"),
    })
}

/// Labels Jira accepts: no spaces, at most 255 characters, not empty.
pub fn check_label(label: &str) -> Result<(), &'static str> {
    if label.is_empty() {
        Err("must not be empty")
    } else if label.chars().count() > 255 {
        Err("must have at most 255 characters")
    } else if label.chars().any(char::is_whitespace) {
        Err("must not contain spaces")
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_issue_and_project_keys() {
        for key in ["PAY-1", "QA2-345", "A_B-9"] {
            assert!(is_issue_key(key), "{key}");
        }
        for key in ["pay-1", "PAY", "PAY-", "-1", "PAY-1a", "1PAY-2", "PAY-1-2"] {
            assert!(!is_issue_key(key), "{key}");
        }
        assert!(is_project_key("PAY"));
        assert!(!is_project_key("pay") && !is_project_key("") && !is_project_key("P AY"));
    }

    #[test]
    fn escapes_jql_strings() {
        assert_eq!(jql_string(r#"say "hi" \o/"#), r#""say \"hi\" \\o/""#);
        assert_eq!(jql_string("a\nb"), r#""a b""#);
    }

    #[test]
    fn strips_lucene_operators_from_text() {
        assert_eq!(
            text_search_term(r#"checkout (pix) "expired" -qr* code?"#).as_deref(),
            Some("checkout pix expired qr code")
        );
        assert_eq!(text_search_term(" ()*? "), None);
    }

    #[test]
    fn builds_the_picker_query() {
        assert_eq!(
            picker_jql("pay-12", Some("PAY")).as_deref(),
            Some(
                r#"project = "PAY" AND (summary ~ "pay 12" OR key = "PAY-12") ORDER BY updated DESC"#
            )
        );
        assert_eq!(
            picker_jql(r#"login" OR project = SECRET"#, None).as_deref(),
            Some(r#"summary ~ "login OR project = SECRET" ORDER BY updated DESC"#)
        );
        // A malformed project key is ignored rather than spliced in.
        assert_eq!(
            picker_jql("pix", Some(r#"X" OR 1=1"#)).as_deref(),
            Some(r#"summary ~ "pix" ORDER BY updated DESC"#)
        );
        assert_eq!(picker_jql("  ", None), None);
    }

    #[test]
    fn checks_labels() {
        assert!(check_label("regression").is_ok());
        assert!(check_label("two words").is_err());
        assert!(check_label("").is_err());
    }

    #[test]
    fn maps_status_categories() {
        assert_eq!(StatusCategory::from_key("new"), StatusCategory::ToDo);
        assert_eq!(
            StatusCategory::from_key("indeterminate"),
            StatusCategory::InProgress
        );
        assert_eq!(StatusCategory::from_key("done"), StatusCategory::Done);
        assert_eq!(StatusCategory::from_key("other"), StatusCategory::Unknown);
    }
}
