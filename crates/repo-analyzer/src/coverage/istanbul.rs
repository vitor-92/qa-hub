//! Istanbul JSON: `coverage-summary.json` (json-summary reporter) and
//! `coverage-final.json` (json reporter, per statement).

use serde_json::{Map, Value};

use super::{CoverageError, Files, normalize_path};

fn object(bytes: &[u8]) -> Result<Map<String, Value>, CoverageError> {
    match serde_json::from_slice::<Value>(bytes) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(CoverageError::Json(
            "expected an object at the top level".into(),
        )),
        Err(err) => Err(CoverageError::Json(err.to_string())),
    }
}

fn count(value: &Value, metric: &str, field: &str) -> Option<u64> {
    value.get(metric)?.get(field)?.as_u64()
}

pub fn parse_summary(bytes: &[u8]) -> Result<Files, CoverageError> {
    let mut files = Files::new();
    for (key, value) in object(bytes)? {
        if key == "total" {
            continue;
        }
        let (Some(found), Some(hit)) = (
            count(&value, "lines", "total"),
            count(&value, "lines", "covered"),
        ) else {
            continue;
        };
        let branches = count(&value, "branches", "total").zip(count(&value, "branches", "covered"));
        files
            .entry(normalize_path(&key))
            .or_default()
            .summary(found, hit, branches);
    }
    Ok(files)
}

pub fn parse_final(bytes: &[u8]) -> Result<Files, CoverageError> {
    let mut files = Files::new();
    for (key, file) in object(bytes)? {
        let path = file
            .get("path")
            .and_then(Value::as_str)
            .map_or_else(|| normalize_path(&key), normalize_path);
        let acc = files.entry(path).or_default();

        let statement_map = file.get("statementMap").and_then(Value::as_object);
        let hits = file.get("s").and_then(Value::as_object);
        if let (Some(statement_map), Some(hits)) = (statement_map, hits) {
            for (id, count) in hits {
                let line = statement_map
                    .get(id)
                    .and_then(|s| s.get("start"))
                    .and_then(|s| s.get("line"))
                    .and_then(Value::as_u64);
                if let Some(line) = line {
                    acc.line(line, count.as_u64().unwrap_or(0));
                }
            }
        }

        if let Some(branches) = file.get("b").and_then(Value::as_object) {
            for (index, (_, counts)) in branches.iter().enumerate() {
                let Some(counts) = counts.as_array() else {
                    continue;
                };
                for (i, taken) in counts.iter().enumerate() {
                    acc.branch((index as u64, 0, i as u64), taken.as_u64().unwrap_or(0));
                }
            }
        }
    }
    Ok(files)
}
