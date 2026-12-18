//! lcov tracefiles (`lcov.info`).
//!
//! `DA:` and `BRDA:` records are merged per file, so a file reported by
//! several test runs counts once. `LF/LH/BRF/BRH` are used only when a record
//! has no per-line data.

use super::{CoverageError, FileAcc, Files, normalize_path, parse_u64};

pub fn parse(bytes: &[u8]) -> Result<Files, CoverageError> {
    let text = String::from_utf8_lossy(bytes);
    let mut files = Files::new();
    let mut current: Option<String> = None;
    let mut counts = RecordCounts::default();
    let mut saw_source = false;

    for (index, raw) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = raw.trim();
        let Some((key, value)) = line.split_once(':') else {
            if line == "end_of_record" {
                if let Some(path) = current.take() {
                    counts.apply(files.entry(path).or_default());
                }
                counts = RecordCounts::default();
            }
            continue;
        };
        match key {
            "SF" => {
                saw_source = true;
                current = Some(normalize_path(value));
                counts = RecordCounts::default();
            }
            "DA" => {
                let Some(path) = &current else { continue };
                let mut parts = value.split(',');
                let line = parse_u64(parts.next().unwrap_or(""), line_no, "DA line")?;
                let hits = parse_hits(parts.next().unwrap_or(""), line_no)?;
                files.entry(path.clone()).or_default().line(line, hits);
                counts.has_lines = true;
            }
            "BRDA" => {
                let Some(path) = &current else { continue };
                let parts: Vec<&str> = value.split(',').collect();
                if parts.len() < 4 {
                    return Err(CoverageError::Malformed {
                        line: line_no,
                        reason: "BRDA needs line,block,branch,taken".into(),
                    });
                }
                let line = parse_u64(parts[0], line_no, "BRDA line")?;
                let block = parse_u64(parts[1], line_no, "BRDA block").unwrap_or(0);
                let branch = parse_u64(parts[2], line_no, "BRDA branch").unwrap_or(0);
                let taken = if parts[3].trim() == "-" {
                    0
                } else {
                    parse_hits(parts[3], line_no)?
                };
                files
                    .entry(path.clone())
                    .or_default()
                    .branch((line, block, branch), taken);
                counts.has_branches = true;
            }
            "LF" => counts.lf = parse_u64(value, line_no, "LF").ok(),
            "LH" => counts.lh = parse_u64(value, line_no, "LH").ok(),
            "BRF" => counts.brf = parse_u64(value, line_no, "BRF").ok(),
            "BRH" => counts.brh = parse_u64(value, line_no, "BRH").ok(),
            _ => {}
        }
    }
    if let Some(path) = current {
        counts.apply(files.entry(path).or_default());
    }
    if !saw_source {
        return Err(CoverageError::Malformed {
            line: 1,
            reason: "no SF: (source file) records".into(),
        });
    }
    Ok(files)
}

/// Hit counts can be written as floats by some generators (`1.0`).
fn parse_hits(value: &str, line: usize) -> Result<u64, CoverageError> {
    let value = value.trim();
    if let Ok(n) = value.parse::<u64>() {
        return Ok(n);
    }
    match value.parse::<f64>() {
        Ok(f) if f.is_finite() && f >= 0.0 => Ok(f as u64),
        _ => Err(CoverageError::Malformed {
            line,
            reason: format!("hit count is not a number: {value:?}"),
        }),
    }
}

#[derive(Default)]
struct RecordCounts {
    has_lines: bool,
    has_branches: bool,
    lf: Option<u64>,
    lh: Option<u64>,
    brf: Option<u64>,
    brh: Option<u64>,
}

impl RecordCounts {
    fn apply(&self, acc: &mut FileAcc) {
        if self.has_lines || self.has_branches {
            return;
        }
        if let (Some(lf), Some(lh)) = (self.lf, self.lh) {
            let branches = self.brf.zip(self.brh);
            acc.summary(lf, lh, branches);
        }
    }
}
