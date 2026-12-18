//! What QA Hub writes into Jira: the bug report of a failed execution and a
//! test case with its steps, both as Atlassian Document Format.

use qa_hub_atlassian::{
    Adf, BugReport as JiraBugReport, BugReportLink as JiraLink, BugReportStep as JiraStep,
    StepStatus as JiraStepStatus,
    adf::{heading, multiline_text, paragraph, table, table_cell, table_header, table_row, text},
    bug_report_adf, markdown_to_adf,
};

use crate::domain::{bug_report::BugReport, execution::StepStatus, test_case::Step};

/// Makes a QA Hub path such as `/tests/cycles/...` absolute against the
/// public web URL; absolute addresses are kept.
#[must_use]
pub fn absolute_url(public_web_url: &str, address: &str) -> String {
    if address.starts_with("http://") || address.starts_with("https://") {
        address.to_owned()
    } else {
        format!(
            "{}/{}",
            public_web_url.trim_end_matches('/'),
            address.trim_start_matches('/')
        )
    }
}

const fn step_status(status: StepStatus) -> JiraStepStatus {
    match status {
        StepStatus::NotRun => JiraStepStatus::NotRun,
        StepStatus::Passed => JiraStepStatus::Passed,
        StepStatus::Failed => JiraStepStatus::Failed,
        StepStatus::Blocked => JiraStepStatus::Blocked,
        StepStatus::Skipped => JiraStepStatus::Skipped,
    }
}

/// The Jira description of a bug: [`bug_report_adf`] over the report built
/// by the bug-report endpoint, with links made absolute.
#[must_use]
pub fn bug_description(report: &BugReport, public_web_url: &str) -> Adf {
    let mut environment: Vec<(String, String)> = report
        .environment
        .iter()
        .map(|entry| (entry.name.clone(), entry.value.clone()))
        .collect();
    if !report.evidence.is_empty() {
        environment.push((
            "Evidence".into(),
            format!("{} file(s), attached to this issue", report.evidence.len()),
        ));
    }
    let mut notes = String::new();
    if !report.preconditions.is_empty() {
        notes.push_str(&format!("**Preconditions:** {}\n\n", report.preconditions));
    }
    if let Some(comment) = &report.notes {
        notes.push_str(comment);
    }
    let jira = JiraBugReport {
        case_key: report.case_key.clone(),
        case_title: report.case_title.clone(),
        cycle: report.cycle.clone(),
        environment,
        steps: report
            .steps
            .iter()
            .map(|step| JiraStep {
                action: if step.test_data.trim().is_empty() {
                    step.action.clone()
                } else {
                    format!("{}\nTest data: {}", step.action, step.test_data.trim())
                },
                expected: step.expected.clone(),
                actual: step.actual.clone(),
                status: step_status(step.status),
            })
            .collect(),
        notes: Some(notes).filter(|n| !n.trim().is_empty()),
        links: report
            .links
            .iter()
            .map(|link| JiraLink {
                title: link.title.clone(),
                url: absolute_url(public_web_url, &link.url),
            })
            .collect(),
    };
    bug_report_adf(&jira)
}

/// A test case as a Jira description: objective, preconditions, the steps
/// as a table, and a link back to QA Hub.
#[must_use]
pub fn test_case_description(
    key: &str,
    objective: &str,
    preconditions: &str,
    steps: &[Step],
    case_url: &str,
) -> Adf {
    let mut doc = Adf::new();
    doc.push(paragraph(vec![
        text("Test case "),
        text(key).strong().link(case_url),
        text(" from QA Hub."),
    ]));
    if !objective.trim().is_empty() {
        doc.push(heading(3, vec![text("Objective")]));
        doc.content.extend(markdown_to_adf(objective).content);
    }
    if !preconditions.trim().is_empty() {
        doc.push(heading(3, vec![text("Preconditions")]));
        doc.content.extend(markdown_to_adf(preconditions).content);
    }
    if !steps.is_empty() {
        doc.push(heading(3, vec![text("Steps")]));
        let header = table_row(
            ["#", "Action", "Test data", "Expected result"]
                .into_iter()
                .map(|label| table_header(vec![paragraph(vec![text(label)])]))
                .collect(),
        );
        let mut rows = vec![header];
        for (index, step) in steps.iter().enumerate() {
            rows.push(table_row(vec![
                table_cell(vec![paragraph(vec![text((index + 1).to_string())])]),
                table_cell(vec![paragraph(multiline_text(&step.action))]),
                table_cell(vec![paragraph(multiline_text(&step.test_data))]),
                table_cell(vec![paragraph(multiline_text(&step.expected_result))]),
            ]));
        }
        doc.push(table(rows));
    }
    doc
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::domain::bug_report::{BugReportLink, BugReportStep, EnvironmentEntry};

    fn texts(value: &Value, out: &mut Vec<String>) {
        if let Some(text) = value.get("text").and_then(Value::as_str) {
            out.push(text.to_owned());
        }
        for child in value
            .get("content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            texts(child, out);
        }
    }

    #[test]
    fn makes_links_absolute() {
        assert_eq!(
            absolute_url("http://127.0.0.1:3100/", "/tests/cycles/CHK-C1"),
            "http://127.0.0.1:3100/tests/cycles/CHK-C1"
        );
        assert_eq!(
            absolute_url("http://x", "https://ci.example/1"),
            "https://ci.example/1"
        );
    }

    #[test]
    fn bug_description_has_the_steps_table_and_the_link_back() {
        let report = BugReport {
            title: "[CHK-T1] Pix – step 2 failed".into(),
            case_key: "CHK-T1".into(),
            case_title: "Pix".into(),
            cycle: Some("Sprint 43 (CHK-C1)".into()),
            environment: vec![EnvironmentEntry {
                name: "Build".into(),
                value: "2.4.0".into(),
            }],
            preconditions: "A product in stock".into(),
            steps: vec![BugReportStep {
                action: "Pay with Pix".into(),
                test_data: "R$ 10.00".into(),
                expected: "A QR code".into(),
                actual: "Error 500".into(),
                status: StepStatus::Failed,
            }],
            notes: None,
            links: vec![BugReportLink {
                title: "Execution".into(),
                url: "/tests/cycles/CHK-C1/executions/1".into(),
            }],
            evidence: Vec::new(),
        };
        let value = bug_description(&report, "http://127.0.0.1:3100").to_value();
        let json = value.to_string();
        assert!(json.contains(r#""type":"table""#));
        assert!(json.contains("http://127.0.0.1:3100/tests/cycles/CHK-C1/executions/1"));
        let mut all = Vec::new();
        texts(&value, &mut all);
        assert!(all.iter().any(|t| t == "Pay with Pix"));
        assert!(all.iter().any(|t| t == "Test data: R$ 10.00"));
        assert!(all.iter().any(|t| t == "Error 500"));
        assert!(all.iter().any(|t| t.contains("A product in stock")));
    }

    #[test]
    fn test_case_description_tables_the_steps() {
        let steps = vec![
            Step {
                action: "Open the cart".into(),
                test_data: String::new(),
                expected_result: "1 item".into(),
            },
            Step {
                action: "Pay".into(),
                test_data: "Pix".into(),
                expected_result: "Paid".into(),
            },
        ];
        let value = test_case_description(
            "CHK-T2",
            "Pay **fast**",
            "",
            &steps,
            "http://x/tests/cases/CHK-T2",
        )
        .to_value();
        let table = value["content"]
            .as_array()
            .unwrap_or_else(|| panic!("no content"))
            .iter()
            .find(|node| node["type"] == "table")
            .unwrap_or_else(|| panic!("no table in {value}"));
        // A header row and one row per step, four columns each.
        assert_eq!(table["content"].as_array().map(Vec::len), Some(3));
        assert_eq!(
            table["content"][2]["content"].as_array().map(Vec::len),
            Some(4)
        );
        let mut all = Vec::new();
        texts(&value, &mut all);
        assert!(all.iter().any(|t| t == "Open the cart"));
        assert!(all.iter().any(|t| t == "fast"));
    }
}
