//! The bug report built from an execution, ready to be filed in Jira.
//!
//! The shape mirrors `qa_hub_atlassian::BugReport` (case key and title, cycle,
//! environment as name/value pairs, steps with expected and actual results
//! and a status, notes, links), plus a suggested title and the evidence
//! list. The Jira integration turns it into an issue with
//! `bug_report_adf`; until then the API returns it as JSON and Markdown so
//! a tester can paste it anywhere.

use serde::Serialize;
use utoipa::ToSchema;

use super::{
    execution::{ExecutionStatus, StepStatus},
    test_case::Step,
};

/// Jira's limit for an issue summary.
pub const TITLE_MAX: usize = 255;

/// A name and value describing where the test ran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct EnvironmentEntry {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct BugReportStep {
    pub action: String,
    pub test_data: String,
    pub expected: String,
    pub actual: String,
    pub status: StepStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct BugReportLink {
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct BugReportEvidence {
    pub filename: String,
    pub content_type: String,
    pub size_bytes: i64,
    /// Where the file can be downloaded (an authorized API address).
    pub url: String,
    /// The step it was attached to, from 1; `null` for the whole execution.
    pub step: Option<i32>,
}

/// A bug report for one execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct BugReport {
    /// Suggested issue summary, at most 255 characters.
    pub title: String,
    pub case_key: String,
    pub case_title: String,
    /// Cycle name and key, e.g. `Release 2.3 smoke (CHK-C3)`.
    pub cycle: Option<String>,
    pub environment: Vec<EnvironmentEntry>,
    pub preconditions: String,
    pub steps: Vec<BugReportStep>,
    /// The tester's comment.
    pub notes: Option<String>,
    pub links: Vec<BugReportLink>,
    pub evidence: Vec<BugReportEvidence>,
}

/// What the report is built from, gathered by the API.
#[derive(Debug, Clone)]
pub struct BugReportInput<'a> {
    pub case_key: &'a str,
    pub case_title: &'a str,
    pub case_version: i32,
    pub preconditions: &'a str,
    pub cycle_key: Option<&'a str>,
    pub cycle_name: Option<&'a str>,
    /// The cycle's environment, e.g. `staging`.
    pub environment: &'a str,
    pub build: &'a str,
    pub status: ExecutionStatus,
    pub executed_by: Option<&'a str>,
    /// Already formatted, e.g. RFC 3339.
    pub executed_at: Option<&'a str>,
    /// The pinned steps, each with its result in the attempt (if any).
    pub steps: Vec<(&'a Step, Option<(StepStatus, &'a str)>)>,
    pub comment: &'a str,
    pub links: Vec<BugReportLink>,
    pub evidence: Vec<BugReportEvidence>,
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut cut: String = text.chars().take(max.saturating_sub(1)).collect();
    cut.truncate(cut.trim_end().len());
    cut.push('…');
    cut
}

/// Builds the report. The title names the first failed step (or the first
/// blocked one), so the issue list reads like a list of symptoms.
#[must_use]
pub fn build(input: &BugReportInput<'_>) -> BugReport {
    let steps: Vec<BugReportStep> = input
        .steps
        .iter()
        .map(|(step, result)| BugReportStep {
            action: step.action.clone(),
            test_data: step.test_data.clone(),
            expected: step.expected_result.clone(),
            actual: result
                .map(|(_, actual)| actual.to_owned())
                .unwrap_or_default(),
            status: result.map_or(StepStatus::NotRun, |(status, _)| status),
        })
        .collect();

    let first = |wanted: StepStatus| {
        steps
            .iter()
            .position(|step| step.status == wanted)
            .map(|index| (index + 1, &steps[index]))
    };
    let symptom = if let Some((number, step)) = first(StepStatus::Failed) {
        format!("step {number} failed: {}", truncate(&step.action, 80))
    } else if let Some((number, step)) = first(StepStatus::Blocked) {
        format!("blocked at step {number}: {}", truncate(&step.action, 80))
    } else {
        input.status.as_str().replace('_', " ")
    };
    let title = truncate(
        &format!(
            "[{}] {} – {symptom}",
            input.case_key,
            input.case_title.trim()
        ),
        TITLE_MAX,
    );

    let mut environment = Vec::new();
    for (name, value) in [
        ("Environment", input.environment),
        ("Build", input.build),
        ("Executed by", input.executed_by.unwrap_or_default()),
        ("Executed at", input.executed_at.unwrap_or_default()),
    ] {
        if !value.trim().is_empty() {
            environment.push(EnvironmentEntry {
                name: name.into(),
                value: value.trim().into(),
            });
        }
    }
    environment.push(EnvironmentEntry {
        name: "Test case version".into(),
        value: format!("v{}", input.case_version),
    });

    let cycle = match (input.cycle_name, input.cycle_key) {
        (Some(name), Some(key)) => Some(format!("{name} ({key})")),
        (Some(name), None) => Some(name.to_owned()),
        (None, Some(key)) => Some(key.to_owned()),
        (None, None) => None,
    };

    BugReport {
        title,
        case_key: input.case_key.to_owned(),
        case_title: input.case_title.to_owned(),
        cycle,
        environment,
        preconditions: input.preconditions.trim().to_owned(),
        steps,
        notes: Some(input.comment.trim().to_owned()).filter(|notes| !notes.is_empty()),
        links: input.links.clone(),
        evidence: input.evidence.clone(),
    }
}

/// Text safe inside a Markdown table cell.
fn cell(text: &str) -> String {
    let escaped = text.trim().replace('|', "\\|").replace("\r\n", "\n");
    if escaped.is_empty() {
        "–".into()
    } else {
        escaped.replace('\n', "<br>")
    }
}

fn status_label(status: StepStatus) -> &'static str {
    match status {
        StepStatus::NotRun => "Not run",
        StepStatus::Passed => "Passed",
        StepStatus::Failed => "**Failed**",
        StepStatus::Blocked => "**Blocked**",
        StepStatus::Skipped => "Skipped",
    }
}

fn human_size(bytes: i64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{} KB", (bytes + 512) / 1024)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

impl BugReport {
    /// The report as Markdown: what the "Copy as Markdown" button copies and
    /// what a text-only tracker receives.
    #[must_use]
    pub fn to_markdown(&self) -> String {
        let mut out = format!("## {}\n\n", self.title);
        out.push_str(&format!(
            "Found while executing test case **{}** – {}",
            self.case_key, self.case_title
        ));
        if let Some(cycle) = &self.cycle {
            out.push_str(&format!(" in cycle *{cycle}*"));
        }
        out.push_str(".\n");

        if !self.environment.is_empty() {
            out.push_str("\n### Environment\n\n| | |\n|---|---|\n");
            for entry in &self.environment {
                out.push_str(&format!(
                    "| {} | {} |\n",
                    cell(&entry.name),
                    cell(&entry.value)
                ));
            }
        }
        if !self.preconditions.is_empty() {
            out.push_str(&format!("\n### Preconditions\n\n{}\n", self.preconditions));
        }
        if !self.steps.is_empty() {
            out.push_str(
                "\n### Steps to reproduce\n\n| # | Action | Test data | Expected result | Actual result | Status |\n|---|---|---|---|---|---|\n",
            );
            for (index, step) in self.steps.iter().enumerate() {
                out.push_str(&format!(
                    "| {} | {} | {} | {} | {} | {} |\n",
                    index + 1,
                    cell(&step.action),
                    cell(&step.test_data),
                    cell(&step.expected),
                    cell(&step.actual),
                    status_label(step.status),
                ));
            }
            let failures: Vec<(usize, &BugReportStep)> = self
                .steps
                .iter()
                .enumerate()
                .filter(|(_, step)| matches!(step.status, StepStatus::Failed | StepStatus::Blocked))
                .collect();
            if !failures.is_empty() {
                out.push_str("\n### Expected vs actual\n");
                for (index, step) in failures {
                    out.push_str(&format!(
                        "\n**Step {}**\n\n- Expected: {}\n- Actual: {}\n",
                        index + 1,
                        one_line(&step.expected),
                        one_line(&step.actual),
                    ));
                }
            }
        }
        if let Some(notes) = &self.notes {
            out.push_str(&format!("\n### Notes\n\n{notes}\n"));
        }
        if !self.evidence.is_empty() {
            out.push_str("\n### Evidence\n\n");
            for file in &self.evidence {
                let step = file.step.map(|n| format!(", step {n}")).unwrap_or_default();
                out.push_str(&format!(
                    "- [{}]({}) ({}, {}{step})\n",
                    file.filename.replace(['[', ']'], ""),
                    file.url,
                    file.content_type.split(';').next().unwrap_or_default(),
                    human_size(file.size_bytes),
                ));
            }
        }
        if !self.links.is_empty() {
            out.push_str("\n### Links\n\n");
            for link in &self.links {
                out.push_str(&format!(
                    "- [{}]({})\n",
                    link.title.replace(['[', ']'], ""),
                    link.url
                ));
            }
        }
        out
    }
}

fn one_line(text: &str) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.is_empty() {
        "–".into()
    } else {
        joined
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(action: &str, expected: &str) -> Step {
        Step {
            action: action.into(),
            test_data: String::new(),
            expected_result: expected.into(),
        }
    }

    fn input<'a>(steps: Vec<(&'a Step, Option<(StepStatus, &'a str)>)>) -> BugReportInput<'a> {
        BugReportInput {
            case_key: "CHK-T7",
            case_title: "Pay with Pix",
            case_version: 3,
            preconditions: "Sandbox is up",
            cycle_key: Some("CHK-C3"),
            cycle_name: Some("Release 2.3 smoke"),
            environment: "staging",
            build: "2.3.0-rc1",
            status: ExecutionStatus::Failed,
            executed_by: Some("Theo Tester"),
            executed_at: Some("2026-12-01T10:00:00Z"),
            steps,
            comment: "  Fails on every second try.  ",
            links: vec![BugReportLink {
                title: "Execution in QA Hub".into(),
                url: "https://qa.example/tests/cycles/CHK-C3/executions/1".into(),
            }],
            evidence: vec![BugReportEvidence {
                filename: "qr [expired].png".into(),
                content_type: "image/png".into(),
                size_bytes: 2048,
                url: "/api/v1/x".into(),
                step: Some(2),
            }],
        }
    }

    #[test]
    fn the_title_names_the_first_failed_step() {
        let (one, two, three) = (
            step("Open checkout", "Checkout opens"),
            step("Scan the QR code", "Payment is confirmed"),
            step("Open the order", "Order is paid"),
        );
        let report = build(&input(vec![
            (&one, Some((StepStatus::Passed, ""))),
            (&two, Some((StepStatus::Failed, "Spinner never stops"))),
            (&three, Some((StepStatus::Blocked, ""))),
        ]));
        assert_eq!(
            report.title,
            "[CHK-T7] Pay with Pix – step 2 failed: Scan the QR code"
        );
        assert_eq!(report.cycle.as_deref(), Some("Release 2.3 smoke (CHK-C3)"));
        assert_eq!(report.steps[1].actual, "Spinner never stops");
        assert_eq!(report.steps[1].expected, "Payment is confirmed");
        assert_eq!(report.notes.as_deref(), Some("Fails on every second try."));
        assert!(report.environment.contains(&EnvironmentEntry {
            name: "Build".into(),
            value: "2.3.0-rc1".into()
        }));
    }

    #[test]
    fn blocked_and_unrecorded_steps_shape_the_title_too() {
        let (one, two) = (step("Log in", "Home opens"), step("Pay", "Paid"));
        let blocked = build(&input(vec![
            (&one, Some((StepStatus::Blocked, "SSO is down"))),
            (&two, None),
        ]));
        assert_eq!(
            blocked.title,
            "[CHK-T7] Pay with Pix – blocked at step 1: Log in"
        );
        assert_eq!(blocked.steps[1].status, StepStatus::NotRun);

        let mut no_steps = input(Vec::new());
        no_steps.status = ExecutionStatus::Failed;
        assert_eq!(build(&no_steps).title, "[CHK-T7] Pay with Pix – failed");
    }

    #[test]
    fn long_titles_fit_jira() {
        let long = "x".repeat(400);
        let mut data = input(Vec::new());
        data.case_title = &long;
        let title = build(&data).title;
        assert_eq!(title.chars().count(), TITLE_MAX);
        assert!(title.ends_with('…'));
    }

    #[test]
    fn markdown_has_the_steps_table_and_escapes_cells() {
        let (one, two) = (
            step("Type a | b", "Line one\nline two"),
            step("Submit", "Saved"),
        );
        let markdown = build(&input(vec![
            (&one, Some((StepStatus::Passed, ""))),
            (&two, Some((StepStatus::Failed, "Error 500"))),
        ]))
        .to_markdown();

        assert!(markdown.starts_with("## [CHK-T7] Pay with Pix – step 2 failed: Submit\n"));
        assert!(markdown.contains("in cycle *Release 2.3 smoke (CHK-C3)*"));
        assert!(markdown.contains("| 1 | Type a \\| b | – | Line one<br>line two | – | Passed |"));
        assert!(markdown.contains("| 2 | Submit | – | Saved | Error 500 | **Failed** |"));
        assert!(markdown.contains("**Step 2**\n\n- Expected: Saved\n- Actual: Error 500"));
        assert!(markdown.contains("- [qr expired.png](/api/v1/x) (image/png, 2 KB, step 2)"));
        assert!(markdown.contains("| Test case version | v3 |"));
        assert!(markdown.contains("### Notes\n\nFails on every second try."));
    }
}
