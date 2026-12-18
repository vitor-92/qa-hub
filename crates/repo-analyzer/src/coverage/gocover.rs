//! Go coverprofiles (`go test -coverprofile=coverage.out`).
//!
//! Each line is a block: `file.go:startLine.startCol,endLine.endCol stmts count`.
//! Go measures statements, so the report's metric is `statements`. Blocks
//! repeated by `-coverpkg` runs are merged.

use std::collections::BTreeMap;

use super::{CoverageError, Files, normalize_path, parse_u64};

pub fn parse(bytes: &[u8]) -> Result<Files, CoverageError> {
    let text = String::from_utf8_lossy(bytes);
    // (file, range) -> (statements, count)
    let mut blocks: BTreeMap<(String, String), (u64, u64)> = BTreeMap::new();
    let mut saw_mode = false;

    for (index, raw) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("mode:") {
            saw_mode = true;
            continue;
        }
        let mut parts = line.rsplitn(3, ' ');
        let (Some(count), Some(stmts), Some(location)) = (parts.next(), parts.next(), parts.next())
        else {
            return Err(CoverageError::Malformed {
                line: line_no,
                reason: "expected `file:range statements count`".into(),
            });
        };
        let Some((file, range)) = location.rsplit_once(':') else {
            return Err(CoverageError::Malformed {
                line: line_no,
                reason: "missing `:` between file and range".into(),
            });
        };
        let stmts = parse_u64(stmts, line_no, "statement count")?;
        let count = parse_u64(count, line_no, "hit count")?;
        let entry = blocks
            .entry((normalize_path(file), range.to_string()))
            .or_insert((stmts, 0));
        entry.1 = entry.1.saturating_add(count);
    }
    if !saw_mode {
        return Err(CoverageError::Malformed {
            line: 1,
            reason: "missing `mode:` header".into(),
        });
    }

    let mut per_file: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for ((file, _), (stmts, count)) in blocks {
        let entry = per_file.entry(file).or_insert((0, 0));
        entry.0 += stmts;
        if count > 0 {
            entry.1 += stmts;
        }
    }
    let mut files = Files::new();
    for (file, (found, hit)) in per_file {
        files.entry(file).or_default().summary(found, hit, None);
    }
    Ok(files)
}
