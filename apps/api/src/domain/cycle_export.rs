//! Exports of a cycle report: CSV for spreadsheets, Markdown and a
//! printable HTML page for sharing. The Markdown is what Confluence
//! publishing will start from.

use super::{execution::ExecutionStatus, reports::StatusCounts};

/// One execution as it appears in an export.
#[derive(Debug, Clone)]
pub struct ExportExecution {
    pub case_key: String,
    pub case_title: String,
    pub priority: String,
    pub assignee: String,
    pub status: ExecutionStatus,
    pub attempts: i32,
    pub executed_by: String,
    /// Already formatted.
    pub executed_at: String,
    pub case_version: i32,
    /// Defect references, such as `PAY-123`.
    pub defects: Vec<String>,
}

/// Everything an export holds.
#[derive(Debug, Clone)]
pub struct CycleExport {
    pub key: String,
    pub name: String,
    pub project: String,
    pub status: String,
    pub environment: String,
    pub build: String,
    /// Already formatted, e.g. `2026-12-01 – 2026-12-05`.
    pub period: String,
    pub generated_at: String,
    pub counts: StatusCounts,
    /// Name and counts of each assignee.
    pub by_assignee: Vec<(String, StatusCounts)>,
    pub executions: Vec<ExportExecution>,
}

fn label(status: ExecutionStatus) -> &'static str {
    match status {
        ExecutionStatus::NotRun => "Not run",
        ExecutionStatus::InProgress => "In progress",
        ExecutionStatus::Passed => "Passed",
        ExecutionStatus::Failed => "Failed",
        ExecutionStatus::Blocked => "Blocked",
        ExecutionStatus::Skipped => "Skipped",
    }
}

fn percent(rate: Option<f64>) -> String {
    rate.map_or_else(|| "–".into(), |rate| format!("{:.0}%", rate * 100.0))
}

/// A cell a spreadsheet will not run as a formula.
fn safe_cell(value: &str) -> String {
    if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{value}")
    } else {
        value.to_owned()
    }
}

impl CycleExport {
    /// One row per execution, UTF-8 with a byte order mark so Excel reads
    /// accents correctly.
    ///
    /// # Errors
    /// Only if writing to memory fails.
    pub fn to_csv(&self) -> Result<Vec<u8>, csv::Error> {
        let mut writer = csv::Writer::from_writer(b"\xEF\xBB\xBF".to_vec());
        writer.write_record([
            "Key",
            "Title",
            "Priority",
            "Assignee",
            "Status",
            "Attempts",
            "Executed by",
            "Executed at",
            "Case version",
            "Defects",
        ])?;
        for row in &self.executions {
            writer.write_record([
                safe_cell(&row.case_key),
                safe_cell(&row.case_title),
                safe_cell(&row.priority),
                safe_cell(&row.assignee),
                label(row.status).to_owned(),
                row.attempts.to_string(),
                safe_cell(&row.executed_by),
                safe_cell(&row.executed_at),
                format!("v{}", row.case_version),
                safe_cell(&row.defects.join("; ")),
            ])?;
        }
        writer.flush()?;
        writer
            .into_inner()
            .map_err(|error| csv::Error::from(std::io::Error::other(error.to_string())))
    }

    /// A Markdown summary: header facts, the status breakdown, results by
    /// assignee and every failed or blocked execution.
    #[must_use]
    pub fn to_markdown(&self) -> String {
        let md = |text: &str| text.replace('|', "\\|").replace('\n', " ");
        let mut out = format!("# {} – {}\n\n", md(&self.key), md(&self.name));
        for (name, value) in [
            ("Project", &self.project),
            ("Status", &self.status),
            ("Environment", &self.environment),
            ("Build", &self.build),
            ("Planned", &self.period),
            ("Generated", &self.generated_at),
        ] {
            if !value.is_empty() {
                out.push_str(&format!("- **{name}:** {}\n", md(value)));
            }
        }
        let counts = &self.counts;
        out.push_str(&format!(
            "\n## Results\n\n{} executions, pass rate **{}**, {} done.\n\n| Status | Count |\n|---|---:|\n",
            counts.total(),
            percent(counts.pass_rate()),
            percent(Some(counts.progress())),
        ));
        for status in ExecutionStatus::ALL {
            out.push_str(&format!(
                "| {} | {} |\n",
                label(status),
                count_of(counts, status)
            ));
        }
        if !self.by_assignee.is_empty() {
            out.push_str("\n## By assignee\n\n| Assignee | Total | Passed | Failed | Blocked | Not run | Pass rate |\n|---|---:|---:|---:|---:|---:|---:|\n");
            for (name, c) in &self.by_assignee {
                out.push_str(&format!(
                    "| {} | {} | {} | {} | {} | {} | {} |\n",
                    md(name),
                    c.total(),
                    c.passed,
                    c.failed,
                    c.blocked,
                    c.not_run,
                    percent(c.pass_rate()),
                ));
            }
        }
        let problems: Vec<&ExportExecution> = self
            .executions
            .iter()
            .filter(|e| matches!(e.status, ExecutionStatus::Failed | ExecutionStatus::Blocked))
            .collect();
        out.push_str("\n## Failed and blocked\n\n");
        if problems.is_empty() {
            out.push_str("None.\n");
        } else {
            out.push_str("| Key | Title | Status | Defects |\n|---|---|---|---|\n");
            for row in problems {
                out.push_str(&format!(
                    "| {} | {} | {} | {} |\n",
                    md(&row.case_key),
                    md(&row.case_title),
                    label(row.status),
                    if row.defects.is_empty() {
                        "–".into()
                    } else {
                        md(&row.defects.join(", "))
                    },
                ));
            }
        }
        out
    }

    /// A self-contained page that prints well: the Markdown summary's
    /// content plus the full execution list, every value HTML-escaped.
    #[must_use]
    pub fn to_html(&self) -> String {
        let counts = &self.counts;
        let mut rows = String::new();
        for row in &self.executions {
            rows.push_str(&format!(
                "<tr><td class=\"mono\">{}</td><td>{}</td><td>{}</td><td>{}</td><td class=\"s-{}\">{}</td><td>{}</td><td>{}</td></tr>\n",
                escape(&row.case_key),
                escape(&row.case_title),
                escape(&row.priority),
                escape(&row.assignee),
                row.status.as_str(),
                label(row.status),
                escape(&row.executed_at),
                escape(&row.defects.join(", ")),
            ));
        }
        let mut breakdown = String::new();
        for status in ExecutionStatus::ALL {
            breakdown.push_str(&format!(
                "<tr><th scope=\"row\">{}</th><td>{}</td></tr>",
                label(status),
                count_of(counts, status)
            ));
        }
        let facts: String = [
            ("Project", &self.project),
            ("Status", &self.status),
            ("Environment", &self.environment),
            ("Build", &self.build),
            ("Planned", &self.period),
            ("Generated", &self.generated_at),
        ]
        .into_iter()
        .filter(|(_, value)| !value.is_empty())
        .map(|(name, value)| format!("<dt>{name}</dt><dd>{}</dd>", escape(value)))
        .collect();
        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>{key} – {name}</title>
<style>
  body {{ font: 14px/1.5 system-ui, sans-serif; color: #111; margin: 2rem; }}
  h1 {{ font-size: 1.5rem; margin: 0 0 1rem; }}
  dl {{ display: grid; grid-template-columns: max-content 1fr; gap: .25rem 1rem; }}
  dt {{ font-weight: 600; }} dd {{ margin: 0; }}
  table {{ border-collapse: collapse; width: 100%; margin: 1rem 0; }}
  th, td {{ border: 1px solid #ccc; padding: .35rem .5rem; text-align: left; vertical-align: top; }}
  .mono {{ font-family: ui-monospace, monospace; }}
  .s-passed {{ color: #0a7a4b; }} .s-failed {{ color: #b3261e; }} .s-blocked {{ color: #8a5a00; }}
  @media print {{ body {{ margin: 0; }} }}
</style>
</head>
<body>
<h1>{key} – {name}</h1>
<dl>{facts}</dl>
<p>{total} executions · pass rate <strong>{pass_rate}</strong> · {progress} done</p>
<table><caption>Status breakdown</caption>{breakdown}</table>
<table>
<caption>Executions</caption>
<thead><tr><th>Key</th><th>Title</th><th>Priority</th><th>Assignee</th><th>Status</th><th>Executed at</th><th>Defects</th></tr></thead>
<tbody>
{rows}</tbody>
</table>
</body>
</html>
"#,
            key = escape(&self.key),
            name = escape(&self.name),
            total = counts.total(),
            pass_rate = percent(counts.pass_rate()),
            progress = percent(Some(counts.progress())),
        )
    }
}

const fn count_of(counts: &StatusCounts, status: ExecutionStatus) -> i64 {
    match status {
        ExecutionStatus::NotRun => counts.not_run,
        ExecutionStatus::InProgress => counts.in_progress,
        ExecutionStatus::Passed => counts.passed,
        ExecutionStatus::Failed => counts.failed,
        ExecutionStatus::Blocked => counts.blocked,
        ExecutionStatus::Skipped => counts.skipped,
    }
}

/// Escapes text for HTML element content and attribute values.
#[must_use]
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn export() -> CycleExport {
        let executions = vec![
            ExportExecution {
                case_key: "CHK-T1".into(),
                case_title: "Pay with <script>alert(1)</script>".into(),
                priority: "High".into(),
                assignee: "Theo Tester".into(),
                status: ExecutionStatus::Failed,
                attempts: 2,
                executed_by: "Theo Tester".into(),
                executed_at: "2026-12-01 10:00".into(),
                case_version: 3,
                defects: vec!["PAY-9".into(), "PAY-10".into()],
            },
            ExportExecution {
                case_key: "CHK-T2".into(),
                case_title: "=HYPERLINK(\"http://evil\")".into(),
                priority: "Low".into(),
                assignee: String::new(),
                status: ExecutionStatus::Passed,
                attempts: 1,
                executed_by: String::new(),
                executed_at: String::new(),
                case_version: 1,
                defects: Vec::new(),
            },
        ];
        CycleExport {
            key: "CHK-C3".into(),
            name: "Release 2.3 smoke".into(),
            project: "Checkout".into(),
            status: "In progress".into(),
            environment: "staging".into(),
            build: "2.3.0".into(),
            period: String::new(),
            generated_at: "2026-12-18".into(),
            counts: executions.iter().map(|e| e.status).collect(),
            by_assignee: vec![(
                "Theo Tester".into(),
                [ExecutionStatus::Failed].into_iter().collect(),
            )],
            executions,
        }
    }

    #[test]
    fn csv_has_a_row_per_execution_and_defuses_formulas() {
        let csv = String::from_utf8(export().to_csv().unwrap()).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with("\u{feff}Key,Title,Priority"));
        assert!(lines[1].contains("Failed,2,Theo Tester"));
        assert!(lines[1].ends_with("v3,PAY-9; PAY-10"));
        assert!(lines[2].contains("\"'=HYPERLINK(\"\"http://evil\"\")\""));
    }

    #[test]
    fn markdown_summarises_results_and_problems() {
        let markdown = export().to_markdown();
        assert!(markdown.starts_with("# CHK-C3 – Release 2.3 smoke\n"));
        assert!(markdown.contains("2 executions, pass rate **50%**, 100% done."));
        assert!(markdown.contains("| Failed | 1 |"));
        assert!(
            markdown.contains(
                "| CHK-T1 | Pay with <script>alert(1)</script> | Failed | PAY-9, PAY-10 |"
            )
        );
        assert!(markdown.contains("| Theo Tester | 1 | 0 | 1 | 0 | 0 | 0% |"));
    }

    #[test]
    fn html_escapes_every_value() {
        let html = export().to_html();
        assert!(html.contains("Pay with &lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!html.contains("<script>"));
        assert!(html.contains("<td class=\"s-failed\">Failed</td>"));
    }
}
