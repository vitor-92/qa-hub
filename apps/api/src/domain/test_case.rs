//! Test case content and the rules it must follow.
//!
//! [`CaseContent`] is everything that makes up a test case's meaning: the
//! fields a tester reads, its steps and its links. It is what a version
//! snapshot stores, what "did this save change anything?" compares, and what
//! both the JSON API and the CSV import validate through [`CaseContent::problems`].
//! Where a case is filed (its folder) and whether it is archived are not
//! content, so they never create a version.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

pub const TITLE_MAX: usize = 255;
pub const LONG_TEXT_MAX: usize = 10_000;
pub const STEP_TEXT_MAX: usize = 4_000;
pub const STEPS_MAX: usize = 100;
pub const LABELS_MAX: usize = 20;
pub const LABEL_MAX: usize = 40;
pub const LINKS_MAX: usize = 50;
pub const LINK_REF_MAX: usize = 2_000;
pub const LINK_TITLE_MAX: usize = 200;
pub const ESTIMATE_MAX_MINUTES: i32 = 10_080;

/// How much a failure of this case would hurt. Sorted from most to least
/// important, which is also the database enum's order.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, ToSchema, sqlx::Type,
)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "test_case_priority", rename_all = "snake_case")]
pub enum Priority {
    Critical,
    High,
    #[default]
    Medium,
    Low,
}

/// Lifecycle of a case: drafted, ready to be executed, or kept only for history.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, ToSchema, sqlx::Type,
)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "test_case_status", rename_all = "snake_case")]
pub enum Status {
    #[default]
    Draft,
    Ready,
    Deprecated,
}

/// What kind of testing the case does.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, ToSchema, sqlx::Type,
)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "test_case_type", rename_all = "snake_case")]
pub enum CaseType {
    #[default]
    Functional,
    Smoke,
    Regression,
    Integration,
    E2e,
    Performance,
    Security,
    Usability,
    Accessibility,
}

/// Whether the case runs by hand, is automated, or is planned for automation.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, ToSchema, sqlx::Type,
)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "test_automation", rename_all = "snake_case")]
pub enum Automation {
    #[default]
    Manual,
    Automated,
    ToAutomate,
}

/// Who wrote the case: a person, the AI Studio, or a CSV import.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, ToSchema, sqlx::Type,
)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "test_case_source", rename_all = "snake_case")]
pub enum Source {
    #[default]
    Manual,
    Ai,
    Import,
}

/// What a link points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "test_link_kind", rename_all = "snake_case")]
pub enum LinkKind {
    /// A Jira issue key such as `PAY-123`.
    JiraIssue,
    /// Any `http(s)` address.
    Url,
    /// A Confluence page address or numeric page id.
    ConfluencePage,
}

/// Why a version was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "test_case_change", rename_all = "snake_case")]
pub enum ChangeKind {
    Created,
    Edited,
    /// The content of an earlier version was brought back.
    Restored,
    Imported,
    BulkEdited,
}

macro_rules! all_and_names {
    ($ty:ty, [$($variant:ident => $name:literal),+ $(,)?]) => {
        impl $ty {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            pub const NAMES: &'static [&'static str] = &[$($name),+];

            /// The `snake_case` name used in JSON, query strings and the database.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $name),+
                }
            }

            /// Parses the `snake_case` name, ignoring case and treating spaces
            /// and hyphens as underscores ("To automate" is `to_automate`).
            #[must_use]
            pub fn parse(input: &str) -> Option<Self> {
                let normalized = input.trim().to_ascii_lowercase().replace([' ', '-'], "_");
                Self::ALL.iter().copied().find(|value| value.as_str() == normalized)
            }
        }
    };
}

all_and_names!(Priority, [Critical => "critical", High => "high", Medium => "medium", Low => "low"]);
all_and_names!(Status, [Draft => "draft", Ready => "ready", Deprecated => "deprecated"]);
all_and_names!(CaseType, [
    Functional => "functional",
    Smoke => "smoke",
    Regression => "regression",
    Integration => "integration",
    E2e => "e2e",
    Performance => "performance",
    Security => "security",
    Usability => "usability",
    Accessibility => "accessibility",
]);
all_and_names!(Automation, [Manual => "manual", Automated => "automated", ToAutomate => "to_automate"]);
all_and_names!(LinkKind, [JiraIssue => "jira_issue", Url => "url", ConfluencePage => "confluence_page"]);

/// One step: what to do, with which data, and what should happen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Step {
    #[schema(example = "Pay with the card 4000 0000 0000 0002")]
    pub action: String,
    #[serde(default)]
    pub test_data: String,
    #[serde(default)]
    #[schema(example = "The payment is declined with \"Card declined\"")]
    pub expected_result: String,
}

/// A requirement, issue or page the case covers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Link {
    pub kind: LinkKind,
    /// Issue key, address or page id, depending on `kind`.
    #[schema(example = "PAY-123")]
    #[serde(rename = "ref")]
    pub reference: String,
    #[serde(default)]
    pub title: String,
}

/// Everything a version of a test case holds.
///
/// Snapshots written by older code are read back with this type too, so a
/// field added later must have a `#[serde(default)]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct CaseContent {
    pub title: String,
    #[serde(default)]
    pub objective: String,
    #[serde(default)]
    pub preconditions: String,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default)]
    pub status: Status,
    #[serde(rename = "type", default)]
    pub case_type: CaseType,
    #[serde(default)]
    pub automation: Automation,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub estimated_minutes: Option<i32>,
    /// A member of the workspace responsible for the case.
    #[serde(default)]
    pub owner_id: Option<Uuid>,
    #[serde(default)]
    pub steps: Vec<Step>,
    #[serde(default)]
    pub links: Vec<Link>,
}

/// A rule broken by some field of a case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Path of the field, such as `title` or `steps[2].action`.
    pub field: String,
    pub message: String,
}

impl Problem {
    fn new(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            message: message.into(),
        }
    }
}

impl CaseContent {
    /// A case with this title and every other field at its default.
    #[must_use]
    pub fn titled(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            objective: String::new(),
            preconditions: String::new(),
            priority: Priority::default(),
            status: Status::default(),
            case_type: CaseType::default(),
            automation: Automation::default(),
            labels: Vec::new(),
            estimated_minutes: None,
            owner_id: None,
            steps: Vec::new(),
            links: Vec::new(),
        }
    }

    /// Trims text, drops steps and links that are entirely blank, and cleans
    /// the labels (see [`normalize_labels`]). Run before [`Self::problems`]
    /// and before comparing two contents.
    #[must_use]
    pub fn normalized(mut self) -> Self {
        trim_in_place(&mut self.title);
        trim_in_place(&mut self.objective);
        trim_in_place(&mut self.preconditions);
        self.labels = normalize_labels(&self.labels);
        for step in &mut self.steps {
            trim_in_place(&mut step.action);
            trim_in_place(&mut step.test_data);
            trim_in_place(&mut step.expected_result);
        }
        self.steps.retain(|step| {
            !(step.action.is_empty()
                && step.test_data.is_empty()
                && step.expected_result.is_empty())
        });
        for link in &mut self.links {
            trim_in_place(&mut link.reference);
            trim_in_place(&mut link.title);
        }
        self.links
            .retain(|link| !(link.reference.is_empty() && link.title.is_empty()));
        self
    }

    /// Every rule the content breaks. Empty when it may be saved.
    #[must_use]
    pub fn problems(&self) -> Vec<Problem> {
        let mut problems = Vec::new();

        if self.title.is_empty() {
            problems.push(Problem::new("title", "is required"));
        } else if self.title.chars().count() > TITLE_MAX {
            problems.push(Problem::new(
                "title",
                format!("must have at most {TITLE_MAX} characters"),
            ));
        }
        for (field, value) in [
            ("objective", &self.objective),
            ("preconditions", &self.preconditions),
        ] {
            if value.chars().count() > LONG_TEXT_MAX {
                problems.push(Problem::new(
                    field,
                    format!("must have at most {LONG_TEXT_MAX} characters"),
                ));
            }
        }
        if let Some(minutes) = self.estimated_minutes
            && !(1..=ESTIMATE_MAX_MINUTES).contains(&minutes)
        {
            problems.push(Problem::new(
                "estimated_minutes",
                format!("must be between 1 and {ESTIMATE_MAX_MINUTES} minutes"),
            ));
        }

        if self.labels.len() > LABELS_MAX {
            problems.push(Problem::new(
                "labels",
                format!("must have at most {LABELS_MAX} labels"),
            ));
        }
        for label in &self.labels {
            if let Err(message) = check_label(label) {
                problems.push(Problem::new("labels", format!("{label:?} {message}")));
            }
        }

        if self.steps.len() > STEPS_MAX {
            problems.push(Problem::new(
                "steps",
                format!("must have at most {STEPS_MAX} steps"),
            ));
        }
        for (index, step) in self.steps.iter().enumerate() {
            let at = |name: &str| format!("steps[{index}].{name}");
            if step.action.is_empty() {
                problems.push(Problem::new(at("action"), "is required"));
            }
            for (name, value) in [
                ("action", &step.action),
                ("test_data", &step.test_data),
                ("expected_result", &step.expected_result),
            ] {
                if value.chars().count() > STEP_TEXT_MAX {
                    problems.push(Problem::new(
                        at(name),
                        format!("must have at most {STEP_TEXT_MAX} characters"),
                    ));
                }
            }
        }

        if self.links.len() > LINKS_MAX {
            problems.push(Problem::new(
                "links",
                format!("must have at most {LINKS_MAX} links"),
            ));
        }
        for (index, link) in self.links.iter().enumerate() {
            if let Err(message) = check_link_ref(link.kind, &link.reference) {
                problems.push(Problem::new(format!("links[{index}].ref"), message));
            }
            if link.title.chars().count() > LINK_TITLE_MAX {
                problems.push(Problem::new(
                    format!("links[{index}].title"),
                    format!("must have at most {LINK_TITLE_MAX} characters"),
                ));
            }
        }

        problems
    }
}

fn trim_in_place(value: &mut String) {
    let trimmed = value.trim();
    if trimmed.len() != value.len() {
        *value = trimmed.to_owned();
    }
}

/// Trims labels, drops empty ones and duplicates (ignoring case, keeping the
/// first spelling), and keeps the order they were given in.
#[must_use]
pub fn normalize_labels(labels: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    labels
        .iter()
        .map(|label| label.trim())
        .filter(|label| !label.is_empty())
        .filter(|label| seen.insert(label.to_lowercase()))
        .map(ToOwned::to_owned)
        .collect()
}

/// Labels are single tokens: they travel `;`-separated in CSV files and
/// `,`-separated in filter URLs.
fn check_label(label: &str) -> Result<(), &'static str> {
    if label.chars().count() > LABEL_MAX {
        return Err("is longer than 40 characters");
    }
    if label
        .chars()
        .any(|c| c.is_whitespace() || c == ',' || c == ';')
    {
        return Err("may not contain spaces, commas or semicolons");
    }
    Ok(())
}

fn is_http_url(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"));
    rest.is_some_and(|rest| !rest.is_empty() && !rest.chars().any(char::is_whitespace))
}

/// A Jira issue key: a project key, a hyphen and a number (`PAY-123`).
#[must_use]
pub fn is_jira_issue_key(value: &str) -> bool {
    let Some((project, number)) = value.split_once('-') else {
        return false;
    };
    project.len() >= 2
        && project.starts_with(|c: char| c.is_ascii_uppercase())
        && project
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        && !number.is_empty()
        && number.chars().all(|c| c.is_ascii_digit())
}

/// Checks a link's reference against its kind. Also used for the defect
/// links of executions.
pub fn check_link_ref(kind: LinkKind, reference: &str) -> Result<(), String> {
    if reference.is_empty() {
        return Err("is required".into());
    }
    if reference.chars().count() > LINK_REF_MAX {
        return Err(format!("must have at most {LINK_REF_MAX} characters"));
    }
    let valid = match kind {
        LinkKind::JiraIssue => is_jira_issue_key(reference),
        LinkKind::Url => is_http_url(reference),
        LinkKind::ConfluencePage => {
            is_http_url(reference) || reference.chars().all(|c| c.is_ascii_digit())
        }
    };
    if valid {
        Ok(())
    } else {
        Err(match kind {
            LinkKind::JiraIssue => "must be a Jira issue key such as PAY-123".into(),
            LinkKind::Url => "must be an http or https address".into(),
            LinkKind::ConfluencePage => "must be a page address or a numeric page id".into(),
        })
    }
}

/// The kind a bare reference most likely is: an issue key, otherwise an address.
#[must_use]
pub fn guess_link_kind(reference: &str) -> LinkKind {
    if is_jira_issue_key(reference) {
        LinkKind::JiraIssue
    } else if reference.to_ascii_lowercase().contains("/wiki/")
        || reference.to_ascii_lowercase().contains("confluence")
    {
        LinkKind::ConfluencePage
    } else {
        LinkKind::Url
    }
}

/// The display key of case `number` in project `project_key`: `CHK-T12`.
#[must_use]
pub fn case_key(project_key: &str, number: i32) -> String {
    format!("{project_key}-T{number}")
}

/// Rules for a folder name: 1 to 120 characters, no surrounding spaces, and
/// no `/`, which separates folders in CSV paths.
pub fn check_folder_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("is required");
    }
    if name.chars().count() > 120 {
        return Err("must have at most 120 characters");
    }
    if name.contains('/') {
        return Err("may not contain \"/\"");
    }
    Ok(())
}

/// Splits a CSV folder path such as `Payment / Pix` into its folder names.
/// An empty path is the project root. Empty segments (`A//B`) are an error.
pub fn split_folder_path(path: &str) -> Result<Vec<String>, String> {
    let path = path.trim();
    if path.is_empty() {
        return Ok(Vec::new());
    }
    path.split('/')
        .map(|segment| {
            let name = segment.trim();
            check_folder_name(name)
                .map(|()| name.to_owned())
                .map_err(|message| format!("folder name {name:?} {message}"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(action: &str) -> Step {
        Step {
            action: action.into(),
            test_data: String::new(),
            expected_result: String::new(),
        }
    }

    fn fields(problems: &[Problem]) -> Vec<&str> {
        problems.iter().map(|p| p.field.as_str()).collect()
    }

    #[test]
    fn enums_parse_their_names_loosely() {
        assert_eq!(Priority::parse(" High "), Some(Priority::High));
        assert_eq!(
            Automation::parse("To automate"),
            Some(Automation::ToAutomate)
        );
        assert_eq!(
            Automation::parse("to-automate"),
            Some(Automation::ToAutomate)
        );
        assert_eq!(CaseType::parse("E2E"), Some(CaseType::E2e));
        assert_eq!(Status::parse("approved"), None);
    }

    #[test]
    fn as_str_matches_the_serde_name() {
        for priority in Priority::ALL {
            assert_eq!(
                serde_json::to_value(priority).ok(),
                Some(serde_json::json!(priority.as_str()))
            );
        }
        for kind in CaseType::ALL {
            assert_eq!(
                serde_json::to_value(kind).ok(),
                Some(serde_json::json!(kind.as_str()))
            );
        }
        for automation in Automation::ALL {
            assert_eq!(
                serde_json::to_value(automation).ok(),
                Some(serde_json::json!(automation.as_str()))
            );
        }
    }

    #[test]
    fn normalizing_trims_and_drops_blank_steps_and_links() {
        let mut content = CaseContent::titled("  Pay with Pix ");
        content.steps = vec![step(" Open the cart "), step("   "), step("Pay")];
        content.links = vec![Link {
            kind: LinkKind::Url,
            reference: "  ".into(),
            title: String::new(),
        }];
        content.labels = vec![" pix ".into(), "PIX".into(), String::new(), "smoke".into()];

        let content = content.normalized();

        assert_eq!(content.title, "Pay with Pix");
        assert_eq!(content.steps, [step("Open the cart"), step("Pay")]);
        assert!(content.links.is_empty());
        assert_eq!(content.labels, ["pix", "smoke"]);
    }

    #[test]
    fn a_minimal_case_is_valid() {
        assert!(CaseContent::titled("Login").problems().is_empty());
    }

    #[test]
    fn title_is_required_and_bounded() {
        assert_eq!(fields(&CaseContent::titled("").problems()), ["title"]);
        let long = CaseContent::titled("x".repeat(TITLE_MAX + 1));
        assert_eq!(fields(&long.problems()), ["title"]);
        assert!(
            CaseContent::titled("x".repeat(TITLE_MAX))
                .problems()
                .is_empty()
        );
    }

    #[test]
    fn a_step_needs_an_action() {
        let mut content = CaseContent::titled("Checkout");
        content.steps = vec![
            step("Open the cart"),
            Step {
                action: String::new(),
                test_data: String::new(),
                expected_result: "Cart shows 2 items".into(),
            },
        ];
        assert_eq!(fields(&content.problems()), ["steps[1].action"]);
    }

    #[test]
    fn the_estimate_must_be_positive_and_at_most_a_week() {
        let mut content = CaseContent::titled("Checkout");
        for (minutes, valid) in [(0, false), (1, true), (10_080, true), (10_081, false)] {
            content.estimated_minutes = Some(minutes);
            assert_eq!(content.problems().is_empty(), valid, "{minutes} minutes");
        }
    }

    #[test]
    fn labels_are_single_tokens() {
        let mut content = CaseContent::titled("Checkout");
        content.labels = vec!["happy path".into(), "a;b".into(), "ok".into()];
        assert_eq!(fields(&content.problems()), ["labels", "labels"]);

        content.labels = (0..=LABELS_MAX).map(|i| format!("l{i}")).collect();
        assert_eq!(fields(&content.problems()), ["labels"]);
    }

    #[test]
    fn links_are_checked_against_their_kind() {
        let link = |kind, reference: &str| Link {
            kind,
            reference: reference.into(),
            title: String::new(),
        };
        let mut content = CaseContent::titled("Checkout");
        content.links = vec![
            link(LinkKind::JiraIssue, "PAY-123"),
            link(LinkKind::JiraIssue, "pay-123"),
            link(LinkKind::Url, "https://example.com/req/1"),
            link(LinkKind::Url, "ftp://example.com"),
            link(LinkKind::ConfluencePage, "123456"),
            link(LinkKind::ConfluencePage, "Checkout page"),
        ];
        assert_eq!(
            fields(&content.problems()),
            ["links[1].ref", "links[3].ref", "links[5].ref"]
        );
    }

    #[test]
    fn link_kinds_are_guessed_from_the_reference() {
        assert_eq!(guess_link_kind("PAY-12"), LinkKind::JiraIssue);
        assert_eq!(
            guess_link_kind("https://acme.atlassian.net/wiki/spaces/QA/pages/1"),
            LinkKind::ConfluencePage
        );
        assert_eq!(guess_link_kind("https://example.com"), LinkKind::Url);
    }

    #[test]
    fn content_round_trips_through_a_snapshot() {
        let mut content = CaseContent::titled("Checkout");
        content.case_type = CaseType::E2e;
        content.links = vec![Link {
            kind: LinkKind::JiraIssue,
            reference: "PAY-1".into(),
            title: "Story".into(),
        }];
        let json = serde_json::to_value(&content).unwrap();
        assert_eq!(json["type"], "e2e");
        assert_eq!(json["links"][0]["ref"], "PAY-1");
        let back: CaseContent = serde_json::from_value(json).unwrap();
        assert_eq!(back, content);
    }

    #[test]
    fn old_snapshots_without_newer_fields_still_load() {
        let back: CaseContent =
            serde_json::from_value(serde_json::json!({ "title": "Old" })).unwrap();
        assert_eq!(back, CaseContent::titled("Old"));
    }

    #[test]
    fn keys_use_the_project_key_and_a_t() {
        assert_eq!(case_key("CHK", 12), "CHK-T12");
    }

    #[test]
    fn folder_paths_split_on_slashes() {
        assert_eq!(split_folder_path(""), Ok(Vec::new()));
        assert_eq!(
            split_folder_path(" Payment / Pix "),
            Ok(vec!["Payment".to_owned(), "Pix".to_owned()])
        );
        assert!(split_folder_path("Payment//Pix").is_err());
        assert!(split_folder_path(&"x".repeat(121)).is_err());
    }
}
