//! Rules for AI agent runs: which tasks the API starts, what input each task
//! accepts, and how a generated test case becomes a library case.
//!
//! The agents service validates input again with its own zod schemas; the
//! checks here exist so a bad request is a `422` before a run row is created,
//! and so the API, not the agents service, decides that the web may only
//! point repository tasks at GitHub.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::ToSchema;

use super::test_case::{
    Automation, CaseContent, CaseType, Priority, Problem, Status, Step, normalize_labels,
};

/// An AI task the API may start. Mirrors the agents service's task ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "kebab-case")]
#[sqlx(type_name = "agent_task", rename_all = "kebab-case")]
pub enum AgentTask {
    /// Test cases from a requirement or user story.
    GenerateTestCases,
    /// Test cases from the code of a GitHub repository.
    DesignTestsFromRepository,
    /// A reliability audit of a repository's tests.
    AuditRepository,
    /// A prioritized plan to close the gaps an audit found.
    PlanTestGaps,
    /// A test plan, strategy or release report in Markdown.
    WriteTestDocumentation,
}

impl AgentTask {
    pub const ALL: [Self; 5] = [
        Self::GenerateTestCases,
        Self::DesignTestsFromRepository,
        Self::AuditRepository,
        Self::PlanTestGaps,
        Self::WriteTestDocumentation,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::GenerateTestCases => "generate-test-cases",
            Self::DesignTestsFromRepository => "design-tests-from-repository",
            Self::AuditRepository => "audit-repository",
            Self::PlanTestGaps => "plan-test-gaps",
            Self::WriteTestDocumentation => "write-test-documentation",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|task| task.as_str() == value)
    }

    /// Tasks whose output is a set of test cases that can be saved to the library.
    #[must_use]
    pub const fn generates_cases(self) -> bool {
        matches!(
            self,
            Self::GenerateTestCases | Self::DesignTestsFromRepository
        )
    }
}

/// Lifecycle of a run. `queued` and `running` are active; the others are final.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, ToSchema, sqlx::Type,
)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "agent_run_status", rename_all = "snake_case")]
pub enum AgentRunStatus {
    #[default]
    Queued,
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

impl AgentRunStatus {
    pub const NAMES: [&'static str; 5] = ["queued", "running", "succeeded", "failed", "cancelled"];

    #[must_use]
    pub const fn is_finished(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled)
    }

    /// The status names of the agents service, which match ours.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "queued" => Some(Self::Queued),
            "running" => Some(Self::Running),
            "succeeded" => Some(Self::Succeeded),
            "failed" => Some(Self::Failed),
            "cancelled" => Some(Self::Cancelled),
            _ => None,
        }
    }
}

/// Providers the agents service knows.
pub const PROVIDERS: [&str; 4] = ["claude-code", "codex", "ollama", "replay"];
/// Used when a request names none.
pub const DEFAULT_PROVIDER: &str = "claude-code";

pub const LABEL_MAX: usize = 200;
/// The JSON request body limit is 2 MiB, so uploaded coverage reports are
/// capped below it. The agents service itself accepts up to 5 MB.
pub const COVERAGE_REPORT_MAX: usize = 1_536 * 1_024;
/// Characters of JSON in `audit` (plan-test-gaps) and `data` (documentation).
pub const STRUCTURED_INPUT_MAX: usize = 200_000;

/// Language of generated cases and documents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub enum Language {
    #[serde(rename = "en")]
    En,
    #[serde(rename = "pt-BR")]
    PtBr,
}

/// A public GitHub repository. Local paths are never accepted from the web.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RepositoryInput {
    /// Always `github`.
    #[schema(example = "github")]
    pub kind: String,
    /// `https://github.com/<owner>/<repo>`.
    #[schema(example = "https://github.com/acme/shop")]
    pub url: String,
    /// Branch or tag; the default branch when omitted.
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
}

/// Input of `generate-test-cases`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GenerateTestCasesInput {
    /// User story, acceptance criteria or spec excerpt. 20 to 30,000 characters.
    pub requirement: String,
    /// Product or domain context, up to 10,000 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    /// 3 to 60. Default 20.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_cases: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
}

/// Input of `design-tests-from-repository`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DesignTestsFromRepositoryInput {
    pub repository: RepositoryInput,
    /// Feature, directory or file to focus on. Up to 500 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// 3 to 60. Default 25.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_cases: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
}

/// Input of `audit-repository`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AuditRepositoryInput {
    pub repository: RepositoryInput,
    /// Area to look at more closely. Up to 500 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<String>,
    /// Text of an lcov, Cobertura, JaCoCo, Go or Istanbul report, up to 1.5 MiB.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage_report: Option<String>,
}

/// Input of `plan-test-gaps`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlanTestGapsInput {
    pub repository: RepositoryInput,
    /// The output of an `audit-repository` run for the same repository.
    #[schema(value_type = Object)]
    pub audit: Value,
    /// Team capacity, e.g. "two engineers, half time, 4 weeks". Up to 300 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capacity: Option<String>,
}

/// Kind of test document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentKind {
    TestPlan,
    TestStrategy,
    ReleaseTestReport,
}

/// Input of `write-test-documentation`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WriteTestDocumentationInput {
    pub kind: DocumentKind,
    /// 3 to 200 characters.
    pub title: String,
    /// Product, release, scope, constraints. 20 to 30,000 characters.
    pub context: String,
    /// Structured facts as a JSON object, up to 200,000 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Object>)]
    pub data: Option<Map<String, Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locale: Option<Language>,
    /// Who reads it. Up to 200 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audience: Option<String>,
}

/// Input that passed the checks, ready to send to the agents service.
#[derive(Debug, Clone, PartialEq)]
pub struct PreparedInput {
    /// The input to send, with only the known fields.
    pub input: Value,
    /// A name for lists when the caller gave none.
    pub default_label: String,
    /// The repository URL of repository tasks.
    pub repository_url: Option<String>,
}

fn problem(field: impl Into<String>, message: impl Into<String>) -> Problem {
    Problem {
        field: field.into(),
        message: message.into(),
    }
}

fn check_length(problems: &mut Vec<Problem>, field: &str, value: &str, min: usize, max: usize) {
    let length = value.trim().chars().count();
    if length < min {
        problems.push(problem(
            field,
            if min <= 1 {
                "is required".to_owned()
            } else {
                format!("must have at least {min} characters")
            },
        ));
    } else if value.chars().count() > max {
        problems.push(problem(
            field,
            format!("must have at most {max} characters"),
        ));
    }
}

fn check_optional(problems: &mut Vec<Problem>, field: &str, value: Option<&String>, max: usize) {
    if let Some(value) = value {
        check_length(problems, field, value, 0, max);
    }
}

fn check_max_cases(problems: &mut Vec<Problem>, value: Option<u32>) {
    if let Some(count) = value
        && !(3..=60).contains(&count)
    {
        problems.push(problem("input.maxCases", "must be between 3 and 60"));
    }
}

/// `https://github.com/<owner>/<repo>`, optionally with `.git` or a trailing
/// slash, as the agents service accepts it. Owner and repository names use
/// letters, digits, `-`, `_` and `.` only, so no query, fragment or path can
/// ride along.
#[must_use]
pub fn is_github_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://github.com/") else {
        return false;
    };
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    let Some((owner, repo)) = rest.split_once('/') else {
        return false;
    };
    let name_ok = |name: &str| {
        !name.is_empty()
            && name != "."
            && name != ".."
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    let repo = repo.strip_suffix(".git").unwrap_or(repo);
    name_ok(owner) && name_ok(repo)
}

/// A branch or tag name that cannot be read as a git option or a range.
#[must_use]
pub fn is_git_ref(reference: &str) -> bool {
    (1..=200).contains(&reference.len())
        && !reference.starts_with('-')
        && !reference.contains("..")
        && reference
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '-'))
}

fn check_repository(problems: &mut Vec<Problem>, repository: &mut RepositoryInput) {
    if repository.kind != "github" {
        problems.push(problem(
            "input.repository.kind",
            "only GitHub repositories are accepted",
        ));
    }
    repository.url = repository.url.trim().to_owned();
    if !is_github_url(&repository.url) {
        problems.push(problem(
            "input.repository.url",
            "must be https://github.com/<owner>/<repo>",
        ));
    }
    if let Some(reference) = &mut repository.reference {
        *reference = reference.trim().to_owned();
        if reference.is_empty() {
            repository.reference = None;
        } else if !is_git_ref(reference) {
            problems.push(problem(
                "input.repository.ref",
                "must be a branch or tag name",
            ));
        }
    }
}

/// The canonical URL used to group runs of one repository: no `.git`, no
/// trailing slash, lower case (GitHub names are case-insensitive).
#[must_use]
pub fn canonical_repository_url(url: &str) -> String {
    let url = url.trim().trim_end_matches('/');
    url.strip_suffix(".git").unwrap_or(url).to_ascii_lowercase()
}

fn repository_label(repository: &RepositoryInput) -> String {
    let name = repository
        .url
        .trim_start_matches("https://github.com/")
        .trim_end_matches('/')
        .trim_end_matches(".git");
    match &repository.reference {
        Some(reference) => format!("{name}@{reference}"),
        None => name.to_owned(),
    }
}

/// First line of `text`, cut to fit a label.
#[must_use]
pub fn label_from(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    let mut label: String = line.chars().take(120).collect();
    if line.chars().count() > 120 {
        label.push('…');
    }
    label
}

fn json_length(value: &impl Serialize) -> usize {
    serde_json::to_string(value).map_or(usize::MAX, |json| json.chars().count())
}

fn parse<T: serde::de::DeserializeOwned>(input: Value) -> Result<T, Vec<Problem>> {
    serde_json::from_value(input).map_err(|error| vec![problem("input", error.to_string())])
}

fn finish<T: Serialize>(
    value: &T,
    problems: Vec<Problem>,
    default_label: String,
    repository_url: Option<String>,
) -> Result<PreparedInput, Vec<Problem>> {
    if !problems.is_empty() {
        return Err(problems);
    }
    let input =
        serde_json::to_value(value).map_err(|error| vec![problem("input", error.to_string())])?;
    Ok(PreparedInput {
        input,
        default_label,
        repository_url,
    })
}

/// Checks `input` against the task's input shape and returns what to send to
/// the agents service. Field paths in problems start with `input.`.
pub fn prepare_input(task: AgentTask, input: Value) -> Result<PreparedInput, Vec<Problem>> {
    if !input.is_object() {
        return Err(vec![problem("input", "must be a JSON object")]);
    }
    let mut problems = Vec::new();
    match task {
        AgentTask::GenerateTestCases => {
            let value: GenerateTestCasesInput = parse(input)?;
            check_length(
                &mut problems,
                "input.requirement",
                &value.requirement,
                20,
                30_000,
            );
            check_optional(
                &mut problems,
                "input.context",
                value.context.as_ref(),
                10_000,
            );
            check_max_cases(&mut problems, value.max_cases);
            let label = label_from(&value.requirement);
            finish(&value, problems, label, None)
        }
        AgentTask::DesignTestsFromRepository => {
            let mut value: DesignTestsFromRepositoryInput = parse(input)?;
            check_repository(&mut problems, &mut value.repository);
            check_optional(&mut problems, "input.scope", value.scope.as_ref(), 500);
            check_max_cases(&mut problems, value.max_cases);
            let label = repository_label(&value.repository);
            let url = canonical_repository_url(&value.repository.url);
            finish(&value, problems, label, Some(url))
        }
        AgentTask::AuditRepository => {
            let mut value: AuditRepositoryInput = parse(input)?;
            check_repository(&mut problems, &mut value.repository);
            check_optional(&mut problems, "input.focus", value.focus.as_ref(), 500);
            if let Some(report) = &value.coverage_report {
                if report.trim().is_empty() {
                    value.coverage_report = None;
                } else if report.len() > COVERAGE_REPORT_MAX {
                    problems.push(problem(
                        "input.coverageReport",
                        format!("must be at most {} KiB", COVERAGE_REPORT_MAX / 1_024),
                    ));
                }
            }
            let label = repository_label(&value.repository);
            let url = canonical_repository_url(&value.repository.url);
            finish(&value, problems, label, Some(url))
        }
        AgentTask::PlanTestGaps => {
            let mut value: PlanTestGapsInput = parse(input)?;
            check_repository(&mut problems, &mut value.repository);
            if !value.audit.is_object() {
                problems.push(problem(
                    "input.audit",
                    "must be the output of an audit-repository run",
                ));
            } else if json_length(&value.audit) > STRUCTURED_INPUT_MAX {
                problems.push(problem(
                    "input.audit",
                    format!("must be at most {STRUCTURED_INPUT_MAX} characters of JSON"),
                ));
            }
            check_optional(
                &mut problems,
                "input.capacity",
                value.capacity.as_ref(),
                300,
            );
            let label = repository_label(&value.repository);
            let url = canonical_repository_url(&value.repository.url);
            finish(&value, problems, label, Some(url))
        }
        AgentTask::WriteTestDocumentation => {
            let value: WriteTestDocumentationInput = parse(input)?;
            check_length(&mut problems, "input.title", &value.title, 3, 200);
            check_length(&mut problems, "input.context", &value.context, 20, 30_000);
            if let Some(data) = &value.data
                && json_length(data) > STRUCTURED_INPUT_MAX
            {
                problems.push(problem(
                    "input.data",
                    format!("must be at most {STRUCTURED_INPUT_MAX} characters of JSON"),
                ));
            }
            check_optional(
                &mut problems,
                "input.audience",
                value.audience.as_ref(),
                200,
            );
            let label = label_from(&value.title);
            finish(&value, problems, label, None)
        }
    }
}

/// A test case as the agents service generates it (`TestCase` in
/// `apps/agents/src/domain/test-case.ts`). Only the fields the library keeps.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedCase {
    pub title: String,
    #[serde(default)]
    pub objective: String,
    #[serde(default)]
    pub technique: Option<String>,
    #[serde(default)]
    pub priority: Option<Priority>,
    #[serde(default)]
    pub preconditions: Vec<String>,
    #[serde(default)]
    pub steps: Vec<GeneratedStep>,
    #[serde(default)]
    pub test_data: Vec<GeneratedTestData>,
    #[serde(default)]
    pub automation: Option<GeneratedAutomation>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GeneratedStep {
    pub action: String,
    #[serde(default)]
    pub expected: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GeneratedTestData {
    pub name: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GeneratedAutomation {
    pub level: String,
}

/// Changes a reviewer made to a generated case before saving it. Omitted
/// fields keep the generated value.
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
pub struct CaseEdits {
    pub title: Option<String>,
    pub objective: Option<String>,
    /// The whole preconditions text.
    pub preconditions: Option<String>,
    pub priority: Option<Priority>,
    /// Replaces the generated steps.
    pub steps: Option<Vec<Step>>,
    /// Replaces the generated labels.
    pub labels: Option<Vec<String>>,
}

/// A label for the library: one token of at most 40 characters.
fn as_label(text: &str) -> Option<String> {
    let token: String = text
        .trim()
        .chars()
        .map(|c| {
            if c.is_whitespace() || c == ',' || c == ';' || c == '_' {
                '-'
            } else {
                c.to_ascii_lowercase()
            }
        })
        .take(40)
        .collect();
    let token = token.trim_matches('-').to_owned();
    (!token.is_empty()).then_some(token)
}

/// The generated case as library content, with the reviewer's edits applied.
/// Preconditions become a bulleted list followed by the test data and why it
/// was chosen; the design technique and the model's tags become labels.
#[must_use]
pub fn generated_case_content(case: &GeneratedCase, edits: &CaseEdits) -> CaseContent {
    let mut preconditions: Vec<String> = case
        .preconditions
        .iter()
        .map(|line| format!("- {}", line.trim()))
        .collect();
    if !case.test_data.is_empty() {
        if !preconditions.is_empty() {
            preconditions.push(String::new());
        }
        preconditions.push("Test data:".to_owned());
        preconditions.extend(case.test_data.iter().map(|data| {
            if data.reason.trim().is_empty() {
                format!("- {}: {}", data.name.trim(), data.value.trim())
            } else {
                format!(
                    "- {}: {} ({})",
                    data.name.trim(),
                    data.value.trim(),
                    data.reason.trim()
                )
            }
        }));
    }

    let level = case
        .automation
        .as_ref()
        .map(|automation| automation.level.as_str());
    let mut labels: Vec<String> = case
        .technique
        .iter()
        .chain(case.tags.iter())
        .filter_map(|tag| as_label(tag))
        .collect();
    labels.truncate(super::test_case::LABELS_MAX);

    let mut content = CaseContent::titled(case.title.clone());
    content.objective.clone_from(&case.objective);
    content.preconditions = preconditions.join("\n");
    content.priority = case.priority.unwrap_or_default();
    content.status = Status::Draft;
    content.case_type = match level {
        Some("ui") => CaseType::E2e,
        Some("integration" | "api") => CaseType::Integration,
        _ => CaseType::Functional,
    };
    content.automation = match level {
        Some("manual_only") | None => Automation::Manual,
        Some(_) => Automation::ToAutomate,
    };
    content.labels = normalize_labels(&labels);
    content.steps = case
        .steps
        .iter()
        .map(|step| Step {
            action: step.action.clone(),
            test_data: String::new(),
            expected_result: step.expected.clone(),
        })
        .collect();

    if let Some(title) = &edits.title {
        content.title.clone_from(title);
    }
    if let Some(objective) = &edits.objective {
        content.objective.clone_from(objective);
    }
    if let Some(preconditions) = &edits.preconditions {
        content.preconditions.clone_from(preconditions);
    }
    if let Some(priority) = edits.priority {
        content.priority = priority;
    }
    if let Some(steps) = &edits.steps {
        content.steps.clone_from(steps);
    }
    if let Some(labels) = &edits.labels {
        content.labels.clone_from(labels);
    }
    content.normalized()
}

/// The generated cases of a run's output (`testCases` of a `TestCaseSet`).
pub fn generated_cases(output: &Value) -> Result<Vec<GeneratedCase>, String> {
    let cases = output
        .get("testCases")
        .cloned()
        .ok_or_else(|| "the run's output has no test cases".to_owned())?;
    serde_json::from_value(cases).map_err(|error| format!("unexpected test case output: {error}"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use serde_json::json;

    use super::*;

    fn fields(result: Result<PreparedInput, Vec<Problem>>) -> Vec<String> {
        result.unwrap_err().into_iter().map(|p| p.field).collect()
    }

    #[test]
    fn task_names_round_trip() {
        for task in AgentTask::ALL {
            assert_eq!(AgentTask::parse(task.as_str()), Some(task));
            assert_eq!(serde_json::to_value(task).unwrap(), json!(task.as_str()));
        }
        assert_eq!(AgentTask::parse("delete-everything"), None);
    }

    #[test]
    fn github_urls_are_the_only_repositories() {
        for good in [
            "https://github.com/acme/shop",
            "https://github.com/acme/shop.git",
            "https://github.com/acme/shop/",
            "https://github.com/a-b_c.d/e.f-g",
        ] {
            assert!(is_github_url(good), "{good}");
        }
        for bad in [
            "http://github.com/acme/shop",
            "https://gitlab.com/acme/shop",
            "https://github.com/acme",
            "https://github.com/acme/shop/tree/main",
            "https://github.com/acme/shop?x=1",
            "https://github.com/../shop",
            "C:\\repos\\shop",
            "/home/me/shop",
            "file:///etc",
            "https://github.com.evil.test/acme/shop",
        ] {
            assert!(!is_github_url(bad), "{bad}");
        }
    }

    #[test]
    fn refs_cannot_be_options_or_ranges() {
        assert!(is_git_ref("main"));
        assert!(is_git_ref("release/1.2"));
        assert!(!is_git_ref("--upload-pack=x"));
        assert!(!is_git_ref("main..dev"));
        assert!(!is_git_ref("a b"));
        assert!(!is_git_ref(""));
    }

    #[test]
    fn local_repositories_are_refused() {
        let result = prepare_input(
            AgentTask::AuditRepository,
            json!({ "repository": { "kind": "local", "path": "C:/secrets" } }),
        );
        // `path` is not a field of a GitHub repository.
        assert_eq!(fields(result), ["input"]);

        let result = prepare_input(
            AgentTask::AuditRepository,
            json!({ "repository": { "kind": "local", "url": "/etc" } }),
        );
        assert_eq!(
            fields(result),
            ["input.repository.kind", "input.repository.url"]
        );
    }

    #[test]
    fn a_repository_task_gets_a_label_and_a_canonical_url() {
        let prepared = prepare_input(
            AgentTask::AuditRepository,
            json!({ "repository": { "kind": "github", "url": " https://github.com/Acme/Shop.git ", "ref": "main" } }),
        )
        .unwrap();
        assert_eq!(prepared.default_label, "Acme/Shop@main");
        assert_eq!(
            prepared.repository_url.as_deref(),
            Some("https://github.com/acme/shop")
        );
        assert_eq!(
            prepared.input,
            json!({ "repository": { "kind": "github", "url": "https://github.com/Acme/Shop.git", "ref": "main" } })
        );
    }

    #[test]
    fn requirement_rules_match_the_agents_service() {
        assert_eq!(
            fields(prepare_input(
                AgentTask::GenerateTestCases,
                json!({ "requirement": "too short", "maxCases": 2 })
            )),
            ["input.requirement", "input.maxCases"]
        );
        assert_eq!(
            fields(prepare_input(
                AgentTask::GenerateTestCases,
                json!({ "requirement": "A long enough requirement text.", "language": "fr" })
            )),
            ["input"]
        );
        assert_eq!(
            fields(prepare_input(
                AgentTask::GenerateTestCases,
                json!({ "requirement": "A long enough requirement text.", "unknown": true })
            )),
            ["input"]
        );
        let prepared = prepare_input(
            AgentTask::GenerateTestCases,
            json!({ "requirement": "Transfers above 5,000.00 per day are rejected.\nMore", "language": "pt-BR" }),
        )
        .unwrap();
        assert_eq!(
            prepared.default_label,
            "Transfers above 5,000.00 per day are rejected."
        );
        assert_eq!(prepared.input["language"], "pt-BR");
        assert!(prepared.repository_url.is_none());
    }

    #[test]
    fn documentation_and_plan_inputs_are_checked() {
        assert_eq!(
            fields(prepare_input(
                AgentTask::WriteTestDocumentation,
                json!({ "kind": "test_plan", "title": "x", "context": "short" })
            )),
            ["input.title", "input.context"]
        );
        assert_eq!(
            fields(prepare_input(
                AgentTask::PlanTestGaps,
                json!({ "repository": { "kind": "github", "url": "https://github.com/a/b" }, "audit": [] })
            )),
            ["input.audit"]
        );
        assert!(prepare_input(AgentTask::GenerateTestCases, json!([])).is_err());
    }

    fn generated() -> GeneratedCase {
        serde_json::from_value(json!({
            "title": "Transfer above the daily limit is rejected",
            "objective": "Daily limit of 5,000.00",
            "technique": "boundary_values",
            "priority": "critical",
            "preconditions": ["Account A has 10,000.00", "No transfer today"],
            "steps": [{ "action": "Transfer 5,000.01", "expected": "Rejected with 'limit exceeded'" }],
            "testData": [{ "name": "amount", "value": "5000.01", "reason": "one cent above" }],
            "automation": { "level": "api", "rationale": "pure rule" },
            "tags": ["transfers", "daily limit"]
        }))
        .unwrap()
    }

    #[test]
    fn a_generated_case_maps_to_library_content() {
        let content = generated_case_content(&generated(), &CaseEdits::default());
        assert_eq!(content.title, "Transfer above the daily limit is rejected");
        assert_eq!(content.priority, Priority::Critical);
        assert_eq!(content.case_type, CaseType::Integration);
        assert_eq!(content.automation, Automation::ToAutomate);
        assert_eq!(content.status, Status::Draft);
        assert_eq!(
            content.labels,
            ["boundary-values", "transfers", "daily-limit"]
        );
        assert_eq!(
            content.preconditions,
            "- Account A has 10,000.00\n- No transfer today\n\nTest data:\n- amount: 5000.01 (one cent above)"
        );
        assert_eq!(
            content.steps[0].expected_result,
            "Rejected with 'limit exceeded'"
        );
        assert!(content.problems().is_empty());
    }

    #[test]
    fn edits_replace_generated_fields() {
        let edits = CaseEdits {
            title: Some("  Edited title ".into()),
            priority: Some(Priority::Low),
            steps: Some(vec![Step {
                action: "Do it".into(),
                test_data: String::new(),
                expected_result: "Done".into(),
            }]),
            ..CaseEdits::default()
        };
        let content = generated_case_content(&generated(), &edits);
        assert_eq!(content.title, "Edited title");
        assert_eq!(content.priority, Priority::Low);
        assert_eq!(content.steps.len(), 1);
        assert_eq!(content.steps[0].action, "Do it");
    }

    #[test]
    fn output_without_cases_is_an_error() {
        assert!(generated_cases(&json!({ "verdict": "x" })).is_err());
        assert_eq!(
            generated_cases(&json!({ "testCases": [{ "title": "A case title" }] }))
                .unwrap()
                .len(),
            1
        );
    }
}
