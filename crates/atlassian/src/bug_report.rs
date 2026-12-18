//! The bug report QA Hub files in Jira from a failed execution.

use crate::adf::{
    self, Adf, Node, PanelType, StatusColor, bullet_list, heading, list_item, multiline_text,
    panel, paragraph, status, table, table_cell, table_header, table_row, text,
};

/// The outcome of one executed step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepStatus {
    Passed,
    Failed,
    Blocked,
    Skipped,
    NotRun,
}

impl StepStatus {
    fn lozenge(self) -> Node {
        let (label, color) = match self {
            Self::Passed => ("PASSED", StatusColor::Green),
            Self::Failed => ("FAILED", StatusColor::Red),
            Self::Blocked => ("BLOCKED", StatusColor::Yellow),
            Self::Skipped => ("SKIPPED", StatusColor::Neutral),
            Self::NotRun => ("NOT RUN", StatusColor::Neutral),
        };
        status(label, color)
    }
}

/// One step of the execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BugReportStep {
    pub action: String,
    pub expected: String,
    pub actual: String,
    pub status: StepStatus,
}

/// A link to include, e.g. the execution in QA Hub or a CI run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BugReportLink {
    pub title: String,
    pub url: String,
}

/// What QA Hub knows about a failed execution.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BugReport {
    /// The test case key, e.g. `TC-42`.
    pub case_key: String,
    pub case_title: String,
    /// The test cycle name, if the execution belongs to one.
    pub cycle: Option<String>,
    /// Name and value pairs: browser, OS, build, environment URL, ...
    pub environment: Vec<(String, String)>,
    pub steps: Vec<BugReportStep>,
    /// Free text from the tester, in Markdown.
    pub notes: Option<String>,
    pub links: Vec<BugReportLink>,
}

/// Builds the Jira description for a bug report: a summary line, an
/// environment table, the steps table with a status column, the expected
/// and actual results of each failed or blocked step side by side, the
/// tester's notes (Markdown) and links.
pub fn bug_report_adf(report: &BugReport) -> Adf {
    let mut doc = Adf::new();

    let mut summary = vec![
        text("Found while executing test case "),
        text(report.case_key.as_str()).strong(),
    ];
    if !report.case_title.trim().is_empty() {
        summary.push(text(format!(" \u{2013} {}", report.case_title.trim())));
    }
    if let Some(cycle) = report.cycle.as_deref().filter(|c| !c.trim().is_empty()) {
        summary.push(text(" in cycle "));
        summary.push(text(cycle.trim()).em());
    }
    summary.push(text("."));
    doc.push(paragraph(summary));

    if !report.environment.is_empty() {
        doc.push(heading(3, vec![text("Environment")]));
        let rows = report
            .environment
            .iter()
            .map(|(name, value)| {
                table_row(vec![
                    table_header(vec![paragraph(vec![text(name.as_str())])]),
                    table_cell(vec![paragraph(multiline_text(value))]),
                ])
            })
            .collect();
        doc.push(table(rows));
    }

    if !report.steps.is_empty() {
        doc.push(heading(3, vec![text("Steps to reproduce")]));
        let header = table_row(
            ["#", "Action", "Expected result", "Actual result", "Status"]
                .into_iter()
                .map(|h| table_header(vec![paragraph(vec![text(h)])]))
                .collect(),
        );
        let mut rows = vec![header];
        for (index, step) in report.steps.iter().enumerate() {
            rows.push(table_row(vec![
                table_cell(vec![paragraph(vec![text((index + 1).to_string())])]),
                table_cell(vec![paragraph(multiline_text(&step.action))]),
                table_cell(vec![paragraph(multiline_text(&step.expected))]),
                table_cell(vec![paragraph(multiline_text(&step.actual))]),
                table_cell(vec![paragraph(vec![step.status.lozenge()])]),
            ]));
        }
        doc.push(table(rows));
    }

    let failures: Vec<(usize, &BugReportStep)> = report
        .steps
        .iter()
        .enumerate()
        .filter(|(_, s)| matches!(s.status, StepStatus::Failed | StepStatus::Blocked))
        .collect();
    if !failures.is_empty() {
        doc.push(heading(3, vec![text("Expected vs actual")]));
        for (index, step) in failures {
            doc.push(paragraph(vec![
                text(format!("Step {}: ", index + 1)).strong(),
                text(step.action.lines().next().unwrap_or_default()),
            ]));
            doc.push(panel(
                PanelType::Success,
                vec![paragraph(labelled("Expected: ", &step.expected))],
            ));
            doc.push(panel(
                PanelType::Error,
                vec![paragraph(labelled("Actual: ", &step.actual))],
            ));
        }
    }

    if let Some(notes) = report.notes.as_deref().filter(|n| !n.trim().is_empty()) {
        doc.push(heading(3, vec![text("Notes")]));
        doc.content.extend(adf::markdown_to_adf(notes).content);
    }

    let links: Vec<Node> = report
        .links
        .iter()
        .map(|link| {
            let label = if link.title.trim().is_empty() {
                link.url.as_str()
            } else {
                link.title.as_str()
            };
            list_item(vec![paragraph(vec![text(label).link(&link.url)])])
        })
        .collect();
    if !links.is_empty() {
        doc.push(heading(3, vec![text("Links")]));
        doc.push(bullet_list(links));
    }

    doc
}

fn labelled(label: &str, value: &str) -> Vec<Node> {
    let mut nodes = vec![text(label).strong()];
    if value.trim().is_empty() {
        nodes.push(text("(not recorded)").em());
    } else {
        nodes.extend(multiline_text(value));
    }
    nodes
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cell(content: serde_json::Value) -> serde_json::Value {
        json!({ "type": "tableCell", "content": [{ "type": "paragraph", "content": content }] })
    }

    fn header(label: &str) -> serde_json::Value {
        json!({ "type": "tableHeader", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": label }] }] })
    }

    fn plain(value: &str) -> serde_json::Value {
        json!([{ "type": "text", "text": value }])
    }

    #[test]
    fn full_report_snapshot() {
        let report = BugReport {
            case_key: "TC-42".into(),
            case_title: "Checkout with Pix".into(),
            cycle: Some("Release 2.3".into()),
            environment: vec![
                ("Browser".into(), "Chrome 131".into()),
                ("Build".into(), "2.3.0-rc.1".into()),
            ],
            steps: vec![
                BugReportStep {
                    action: "Add an item to the cart".into(),
                    expected: "Cart shows 1 item".into(),
                    actual: "Cart shows 1 item".into(),
                    status: StepStatus::Passed,
                },
                BugReportStep {
                    action: "Pay with Pix".into(),
                    expected: "QR code is shown".into(),
                    actual: "Error 500\nSpinner never stops".into(),
                    status: StepStatus::Failed,
                },
            ],
            notes: Some("Happens only with **coupon** applied.".into()),
            links: vec![BugReportLink {
                title: "Execution in QA Hub".into(),
                url: "https://qa-hub.example/executions/7".into(),
            }],
        };

        let expected = json!({ "type": "doc", "version": 1, "content": [
            { "type": "paragraph", "content": [
                { "type": "text", "text": "Found while executing test case " },
                { "type": "text", "text": "TC-42", "marks": [{ "type": "strong" }] },
                { "type": "text", "text": " \u{2013} Checkout with Pix in cycle " },
                { "type": "text", "text": "Release 2.3", "marks": [{ "type": "em" }] },
                { "type": "text", "text": "." }
            ]},
            { "type": "heading", "attrs": { "level": 3 }, "content": plain("Environment") },
            { "type": "table", "attrs": { "isNumberColumnEnabled": false, "layout": "default" }, "content": [
                { "type": "tableRow", "content": [header("Browser"), cell(plain("Chrome 131"))] },
                { "type": "tableRow", "content": [header("Build"), cell(plain("2.3.0-rc.1"))] }
            ]},
            { "type": "heading", "attrs": { "level": 3 }, "content": plain("Steps to reproduce") },
            { "type": "table", "attrs": { "isNumberColumnEnabled": false, "layout": "default" }, "content": [
                { "type": "tableRow", "content": [
                    header("#"), header("Action"), header("Expected result"), header("Actual result"), header("Status")
                ]},
                { "type": "tableRow", "content": [
                    cell(plain("1")),
                    cell(plain("Add an item to the cart")),
                    cell(plain("Cart shows 1 item")),
                    cell(plain("Cart shows 1 item")),
                    cell(json!([{ "type": "status", "attrs": { "text": "PASSED", "color": "green" } }]))
                ]},
                { "type": "tableRow", "content": [
                    cell(plain("2")),
                    cell(plain("Pay with Pix")),
                    cell(plain("QR code is shown")),
                    cell(json!([
                        { "type": "text", "text": "Error 500" },
                        { "type": "hardBreak" },
                        { "type": "text", "text": "Spinner never stops" }
                    ])),
                    cell(json!([{ "type": "status", "attrs": { "text": "FAILED", "color": "red" } }]))
                ]}
            ]},
            { "type": "heading", "attrs": { "level": 3 }, "content": plain("Expected vs actual") },
            { "type": "paragraph", "content": [
                { "type": "text", "text": "Step 2: ", "marks": [{ "type": "strong" }] },
                { "type": "text", "text": "Pay with Pix" }
            ]},
            { "type": "panel", "attrs": { "panelType": "success" }, "content": [
                { "type": "paragraph", "content": [
                    { "type": "text", "text": "Expected: ", "marks": [{ "type": "strong" }] },
                    { "type": "text", "text": "QR code is shown" }
                ]}
            ]},
            { "type": "panel", "attrs": { "panelType": "error" }, "content": [
                { "type": "paragraph", "content": [
                    { "type": "text", "text": "Actual: ", "marks": [{ "type": "strong" }] },
                    { "type": "text", "text": "Error 500" },
                    { "type": "hardBreak" },
                    { "type": "text", "text": "Spinner never stops" }
                ]}
            ]},
            { "type": "heading", "attrs": { "level": 3 }, "content": plain("Notes") },
            { "type": "paragraph", "content": [
                { "type": "text", "text": "Happens only with " },
                { "type": "text", "text": "coupon", "marks": [{ "type": "strong" }] },
                { "type": "text", "text": " applied." }
            ]},
            { "type": "heading", "attrs": { "level": 3 }, "content": plain("Links") },
            { "type": "bulletList", "content": [
                { "type": "listItem", "content": [{ "type": "paragraph", "content": [
                    { "type": "text", "text": "Execution in QA Hub", "marks": [
                        { "type": "link", "attrs": { "href": "https://qa-hub.example/executions/7" } }
                    ]}
                ]}]}
            ]}
        ]});

        assert_eq!(bug_report_adf(&report).to_value(), expected);
    }

    #[test]
    fn minimal_report_has_only_the_summary() {
        let report = BugReport {
            case_key: "TC-1".into(),
            ..BugReport::default()
        };
        assert_eq!(
            bug_report_adf(&report).to_value(),
            json!({ "type": "doc", "version": 1, "content": [
                { "type": "paragraph", "content": [
                    { "type": "text", "text": "Found while executing test case " },
                    { "type": "text", "text": "TC-1", "marks": [{ "type": "strong" }] },
                    { "type": "text", "text": "." }
                ]}
            ]})
        );
    }

    #[test]
    fn blocked_step_with_empty_actual_is_reported() {
        let report = BugReport {
            case_key: "TC-2".into(),
            steps: vec![BugReportStep {
                action: "Open the admin page".into(),
                expected: "Dashboard loads".into(),
                actual: String::new(),
                status: StepStatus::Blocked,
            }],
            ..BugReport::default()
        };
        let value = bug_report_adf(&report).to_value();
        let content = value["content"].as_array().cloned().unwrap_or_default();
        let actual_panel = &content[content.len() - 1];
        assert_eq!(
            actual_panel,
            &json!({ "type": "panel", "attrs": { "panelType": "error" }, "content": [
                { "type": "paragraph", "content": [
                    { "type": "text", "text": "Actual: ", "marks": [{ "type": "strong" }] },
                    { "type": "text", "text": "(not recorded)", "marks": [{ "type": "em" }] }
                ]}
            ]})
        );
        let steps_table = &content[2];
        assert_eq!(
            steps_table["content"][1]["content"][3],
            json!({ "type": "tableCell", "content": [{ "type": "paragraph" }] })
        );
        assert_eq!(
            steps_table["content"][1]["content"][4]["content"][0]["content"][0]["attrs"]["text"],
            "BLOCKED"
        );
    }
}
