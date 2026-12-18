//! Coverage reports, parsed into one model.
//!
//! Supported: lcov, Cobertura XML, JaCoCo XML, Go coverprofile, and Istanbul
//! `coverage-summary.json` / `coverage-final.json`. [`parse_coverage`] takes
//! bytes, so the API can parse an uploaded report with the same code.

mod gocover;
mod istanbul;
mod lcov;
mod xml;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CoverageFormat {
    Lcov,
    Cobertura,
    Jacoco,
    GoCoverprofile,
    IstanbulSummary,
    IstanbulFinal,
}

impl CoverageFormat {
    /// Parses a format name as given on the command line.
    pub fn from_name(name: &str) -> Option<Self> {
        let format = match name.to_ascii_lowercase().as_str() {
            "lcov" => Self::Lcov,
            "cobertura" => Self::Cobertura,
            "jacoco" => Self::Jacoco,
            "go" | "gocover" | "coverprofile" | "go-coverprofile" => Self::GoCoverprofile,
            "istanbul-summary" | "coverage-summary" => Self::IstanbulSummary,
            "istanbul" | "istanbul-final" | "coverage-final" => Self::IstanbulFinal,
            _ => return None,
        };
        Some(format)
    }

    /// Guesses the format from a file name.
    pub fn from_file_name(name: &str) -> Option<Self> {
        let lower = name
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(name)
            .to_ascii_lowercase();
        let format = match lower.as_str() {
            "lcov.info" => Self::Lcov,
            "coverage-summary.json" => Self::IstanbulSummary,
            "coverage-final.json" => Self::IstanbulFinal,
            "cobertura.xml" | "cobertura-coverage.xml" | "coverage.cobertura.xml" => {
                Self::Cobertura
            }
            "jacoco.xml" | "jacocotestreport.xml" => Self::Jacoco,
            "coverage.out" | "cover.out" | "coverprofile.out" | "c.out" => Self::GoCoverprofile,
            _ if lower.ends_with(".lcov") => Self::Lcov,
            _ => return None,
        };
        Some(format)
    }

    /// Guesses the format from the content.
    pub fn sniff(bytes: &[u8]) -> Option<Self> {
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]);
        let trimmed = head.trim_start_matches('\u{feff}').trim_start();
        if trimmed.starts_with("mode:") {
            return Some(Self::GoCoverprofile);
        }
        if trimmed.starts_with('<') {
            if head.contains("<report") || head.contains("JACOCO") {
                return Some(Self::Jacoco);
            }
            if head.contains("<coverage") {
                return Some(Self::Cobertura);
            }
            return None;
        }
        if trimmed.starts_with('{') {
            if head.contains("\"statementMap\"") {
                return Some(Self::IstanbulFinal);
            }
            if head.contains("\"total\"") || head.contains("\"lines\"") {
                return Some(Self::IstanbulSummary);
            }
            return None;
        }
        let lcov_line = |l: &str| {
            ["TN:", "SF:", "DA:", "LF:", "LH:", "end_of_record"]
                .iter()
                .any(|p| l.starts_with(p))
        };
        if trimmed.lines().take(5).any(lcov_line) {
            return Some(Self::Lcov);
        }
        None
    }
}

/// What a "line" counts. Go reports statements, not lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CoverageMetric {
    Lines,
    Statements,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileCoverage {
    /// As written in the report, with `/` separators; made relative to the
    /// analyzed root when it is under it.
    pub path: String,
    pub lines_found: u64,
    pub lines_hit: u64,
    pub branches_found: Option<u64>,
    pub branches_hit: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverageTotals {
    pub lines_found: u64,
    pub lines_hit: u64,
    /// Rounded to two decimals; `None` when nothing was found.
    pub line_percent: Option<f64>,
    pub branches_found: Option<u64>,
    pub branches_hit: Option<u64>,
    pub branch_percent: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverageReport {
    /// Where the report was read from, when it came from a file.
    pub source: Option<String>,
    pub format: CoverageFormat,
    pub metric: CoverageMetric,
    pub totals: CoverageTotals,
    /// Sorted by path.
    pub files: Vec<FileCoverage>,
}

#[derive(Debug, thiserror::Error)]
pub enum CoverageError {
    #[error("unrecognized coverage format")]
    UnknownFormat,
    #[error("invalid XML: {0}")]
    Xml(String),
    #[error("invalid JSON: {0}")]
    Json(String),
    #[error("line {line}: {reason}")]
    Malformed { line: usize, reason: String },
}

/// Parses a coverage report. With no hint, the format is sniffed from the
/// content.
pub fn parse_coverage(
    bytes: &[u8],
    format_hint: Option<CoverageFormat>,
) -> Result<CoverageReport, CoverageError> {
    let format = format_hint
        .or_else(|| CoverageFormat::sniff(bytes))
        .ok_or(CoverageError::UnknownFormat)?;
    let (metric, files) = match format {
        CoverageFormat::Lcov => (CoverageMetric::Lines, lcov::parse(bytes)?),
        CoverageFormat::Cobertura => (CoverageMetric::Lines, xml::parse_cobertura(bytes)?),
        CoverageFormat::Jacoco => (CoverageMetric::Lines, xml::parse_jacoco(bytes)?),
        CoverageFormat::GoCoverprofile => (CoverageMetric::Statements, gocover::parse(bytes)?),
        CoverageFormat::IstanbulSummary => (CoverageMetric::Lines, istanbul::parse_summary(bytes)?),
        CoverageFormat::IstanbulFinal => (CoverageMetric::Lines, istanbul::parse_final(bytes)?),
    };
    Ok(build(format, metric, files))
}

/// Lines found, lines hit, and branches (found, hit) when known.
type SummaryCounts = (u64, u64, Option<(u64, u64)>);

/// Per-file accumulator: line -> hits, branch key -> taken.
#[derive(Debug, Default)]
pub(crate) struct FileAcc {
    lines: BTreeMap<u64, u64>,
    branches: BTreeMap<(u64, u64, u64), u64>,
    /// Summary counts for formats without per-line data.
    summary: Option<SummaryCounts>,
}

impl FileAcc {
    pub(crate) fn line(&mut self, line: u64, hits: u64) {
        let entry = self.lines.entry(line).or_insert(0);
        *entry = entry.saturating_add(hits);
    }

    pub(crate) fn branch(&mut self, key: (u64, u64, u64), taken: u64) {
        let entry = self.branches.entry(key).or_insert(0);
        *entry = entry.saturating_add(taken);
    }

    pub(crate) fn summary(&mut self, found: u64, hit: u64, branches: Option<(u64, u64)>) {
        self.summary = Some((found, hit, branches));
    }
}

pub(crate) type Files = BTreeMap<String, FileAcc>;

pub(crate) fn normalize_path(path: &str) -> String {
    path.trim().replace('\\', "/")
}

fn build(format: CoverageFormat, metric: CoverageMetric, files: Files) -> CoverageReport {
    let mut out = Vec::with_capacity(files.len());
    for (path, acc) in files {
        let (lines_found, lines_hit, branches) = if acc.lines.is_empty() && acc.branches.is_empty()
        {
            match acc.summary {
                Some(summary) => summary,
                None => continue,
            }
        } else {
            let found = acc.lines.len() as u64;
            let hit = acc.lines.values().filter(|&&h| h > 0).count() as u64;
            let branches = (!acc.branches.is_empty()).then(|| {
                (
                    acc.branches.len() as u64,
                    acc.branches.values().filter(|&&t| t > 0).count() as u64,
                )
            });
            (found, hit, branches)
        };
        out.push(FileCoverage {
            path,
            lines_found,
            lines_hit,
            branches_found: branches.map(|b| b.0),
            branches_hit: branches.map(|b| b.1),
        });
    }
    CoverageReport {
        source: None,
        format,
        metric,
        totals: totals(&out),
        files: out,
    }
}

pub(crate) fn totals(files: &[FileCoverage]) -> CoverageTotals {
    let lines_found: u64 = files.iter().map(|f| f.lines_found).sum();
    let lines_hit: u64 = files.iter().map(|f| f.lines_hit).sum();
    let with_branches: Vec<_> = files
        .iter()
        .filter(|f| f.branches_found.is_some())
        .collect();
    let (branches_found, branches_hit) = if with_branches.is_empty() {
        (None, None)
    } else {
        (
            Some(with_branches.iter().filter_map(|f| f.branches_found).sum()),
            Some(with_branches.iter().filter_map(|f| f.branches_hit).sum()),
        )
    };
    CoverageTotals {
        lines_found,
        lines_hit,
        line_percent: percent(lines_hit, lines_found),
        branches_found,
        branches_hit,
        branch_percent: branches_found.and_then(|f| percent(branches_hit.unwrap_or(0), f)),
    }
}

fn percent(hit: u64, found: u64) -> Option<f64> {
    if found == 0 {
        return None;
    }
    let p = hit as f64 * 100.0 / found as f64;
    Some((p * 100.0).round() / 100.0)
}

pub(crate) fn parse_u64(value: &str, line: usize, what: &str) -> Result<u64, CoverageError> {
    value
        .trim()
        .parse::<u64>()
        .map_err(|_| CoverageError::Malformed {
            line,
            reason: format!("{what} is not a number: {value:?}"),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniffs_formats() {
        assert_eq!(
            CoverageFormat::sniff(b"TN:\nSF:a.js\n"),
            Some(CoverageFormat::Lcov)
        );
        assert_eq!(
            CoverageFormat::sniff(b"mode: set\n"),
            Some(CoverageFormat::GoCoverprofile)
        );
        assert_eq!(
            CoverageFormat::sniff(b"<?xml version=\"1.0\"?>\n<coverage line-rate=\"1\">"),
            Some(CoverageFormat::Cobertura)
        );
        assert_eq!(
            CoverageFormat::sniff(b"<?xml version=\"1.0\"?><report name=\"x\">"),
            Some(CoverageFormat::Jacoco)
        );
        assert_eq!(
            CoverageFormat::sniff(b"{\"total\":{}}"),
            Some(CoverageFormat::IstanbulSummary)
        );
        assert_eq!(
            CoverageFormat::sniff(b"{\"/a.js\":{\"statementMap\":{}}}"),
            Some(CoverageFormat::IstanbulFinal)
        );
        assert_eq!(CoverageFormat::sniff(b"hello"), None);
    }

    #[test]
    fn percent_is_rounded() {
        assert_eq!(percent(1, 3), Some(33.33));
        assert_eq!(percent(0, 0), None);
    }
}
