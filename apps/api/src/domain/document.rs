//! QA documents (test plans, strategies, release reports): their kinds and
//! the rules on their fields.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Longest document title, in characters.
pub const TITLE_MAX: usize = 200;
/// Longest document body, in characters.
pub const BODY_MAX: usize = 200_000;

// Published as `DocKind`: AI Studio's `DocumentKind`, what the documentation
// task can write, is a narrower enum with the same name.
/// What a document in Docs is.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, ToSchema, sqlx::Type,
)]
#[schema(as = DocKind)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "document_kind", rename_all = "snake_case")]
pub enum DocumentKind {
    TestPlan,
    TestStrategy,
    ReleaseTestReport,
    #[default]
    Other,
}

impl DocumentKind {
    pub const ALL: [Self; 4] = [
        Self::TestPlan,
        Self::TestStrategy,
        Self::ReleaseTestReport,
        Self::Other,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TestPlan => "test_plan",
            Self::TestStrategy => "test_strategy",
            Self::ReleaseTestReport => "release_test_report",
            Self::Other => "other",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == raw)
    }
}

/// Where a document came from.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, ToSchema, sqlx::Type,
)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "document_source", rename_all = "snake_case")]
pub enum DocumentSource {
    /// Written in the editor.
    #[default]
    Manual,
    /// Created from a cycle report's Markdown export.
    CycleReport,
    /// Saved from an AI Studio run.
    Ai,
}

/// Trims the title and checks both fields. Returns the problems as
/// `(field, message)` pairs.
#[must_use]
pub fn problems(title: &str, body: &str) -> Vec<(&'static str, String)> {
    let mut problems = Vec::new();
    let title = title.trim();
    if title.is_empty() {
        problems.push(("title", "is required".to_owned()));
    } else if title.chars().count() > TITLE_MAX {
        problems.push(("title", format!("must have at most {TITLE_MAX} characters")));
    }
    if body.chars().count() > BODY_MAX {
        problems.push(("body", format!("must have at most {BODY_MAX} characters")));
    }
    problems
}

/// The first level-one or level-two ATX heading of a Markdown text, used as
/// the title of a document saved without one.
#[must_use]
pub fn title_from_markdown(markdown: &str) -> Option<String> {
    let mut in_fence = false;
    for line in markdown.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        for prefix in ["# ", "## "] {
            if let Some(rest) = trimmed.strip_prefix(prefix) {
                let title = rest.trim().trim_end_matches('#').trim();
                if !title.is_empty() {
                    return Some(title.chars().take(TITLE_MAX).collect());
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_round_trip_their_names() {
        for kind in DocumentKind::ALL {
            assert_eq!(DocumentKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(DocumentKind::parse("memo"), None);
    }

    #[test]
    fn checks_title_and_body() {
        assert!(problems("Release 2.3 test plan", "# Plan").is_empty());
        assert_eq!(problems("  ", "")[0].0, "title");
        assert_eq!(problems(&"x".repeat(201), "")[0].0, "title");
        assert_eq!(problems("ok", &"x".repeat(BODY_MAX + 1))[0].0, "body");
    }

    #[test]
    fn takes_the_title_from_the_first_heading_outside_code() {
        assert_eq!(
            title_from_markdown(
                "```md\n# Not this\n```\n\nIntro\n\n## Checkout test plan ##\n# Later"
            ),
            Some("Checkout test plan".into())
        );
        assert_eq!(title_from_markdown("#hashtag\nplain text"), None);
        assert_eq!(title_from_markdown(""), None);
    }
}
