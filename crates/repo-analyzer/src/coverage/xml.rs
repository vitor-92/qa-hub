//! Cobertura and JaCoCo XML.
//!
//! Streaming with quick-xml: no DOM, no DTD loading, no entity expansion
//! beyond the five predefined ones, so a hostile report cannot pull in
//! external files or blow up memory.

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use super::{CoverageError, Files, normalize_path};

fn attr(e: &BytesStart<'_>, name: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == name)
        .map(|a| {
            a.value
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"")
                .replace("&apos;", "'")
                .replace("&amp;", "&")
        })
}

fn num(e: &BytesStart<'_>, name: &str) -> u64 {
    attr(e, name)
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(0)
}

fn xml_error(reader: &Reader<&[u8]>, err: impl std::fmt::Display) -> CoverageError {
    CoverageError::Xml(format!("at byte {}: {err}", reader.buffer_position()))
}

/// `condition-coverage="50% (1/2)"` -> (1, 2).
fn condition_coverage(value: &str) -> Option<(u64, u64)> {
    let inner = value.split_once('(')?.1.split_once(')')?.0;
    let (hit, total) = inner.split_once('/')?;
    Some((hit.trim().parse().ok()?, total.trim().parse().ok()?))
}

pub fn parse_cobertura(bytes: &[u8]) -> Result<Files, CoverageError> {
    let mut reader = Reader::from_reader(bytes);
    let mut buf = Vec::new();
    let mut files = Files::new();
    let mut current: Option<String> = None;
    let mut methods_depth = 0usize;
    let mut saw_root = false;

    loop {
        let event = reader
            .read_event_into(&mut buf)
            .map_err(|e| xml_error(&reader, e))?;
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let is_empty = matches!(event, Event::Empty(_));
                match e.local_name().as_ref() {
                    "coverage" => saw_root = true,
                    "class" => {
                        current = attr(e, "filename").map(|f| normalize_path(&f));
                        if let (Some(path), true) = (&current, is_empty) {
                            files.entry(path.clone()).or_default();
                            current = None;
                        }
                    }
                    "methods" if !is_empty => methods_depth += 1,
                    "line" if methods_depth == 0 => {
                        if let Some(path) = &current {
                            let line = num(e, "number");
                            let acc = files.entry(path.clone()).or_default();
                            acc.line(line, num(e, "hits"));
                            let is_branch = attr(e, "branch").is_some_and(|b| b == "true");
                            if is_branch
                                && let Some((hit, total)) = attr(e, "condition-coverage")
                                    .and_then(|c| condition_coverage(&c))
                            {
                                for i in 0..total {
                                    acc.branch((line, 0, i), u64::from(i < hit));
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::End(ref e) => match e.local_name().as_ref() {
                "class" => current = None,
                "methods" => methods_depth = methods_depth.saturating_sub(1),
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    if !saw_root {
        return Err(CoverageError::Xml("no <coverage> root element".into()));
    }
    Ok(files)
}

pub fn parse_jacoco(bytes: &[u8]) -> Result<Files, CoverageError> {
    let mut reader = Reader::from_reader(bytes);
    let mut buf = Vec::new();
    let mut files = Files::new();
    let mut package = String::new();
    let mut current: Option<String> = None;
    let mut saw_root = false;

    loop {
        let event = reader
            .read_event_into(&mut buf)
            .map_err(|e| xml_error(&reader, e))?;
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let is_empty = matches!(event, Event::Empty(_));
                match e.local_name().as_ref() {
                    "report" => saw_root = true,
                    "package" if !is_empty => package = attr(e, "name").unwrap_or_default(),
                    "sourcefile" if !is_empty => {
                        let name = attr(e, "name").unwrap_or_default();
                        let path = if package.is_empty() {
                            name
                        } else {
                            format!("{package}/{name}")
                        };
                        current = Some(normalize_path(&path));
                    }
                    "line" => {
                        if let Some(path) = &current {
                            let line = num(e, "nr");
                            let acc = files.entry(path.clone()).or_default();
                            acc.line(line, num(e, "ci"));
                            let covered = num(e, "cb");
                            let total = covered + num(e, "mb");
                            for i in 0..total {
                                acc.branch((line, 0, i), u64::from(i < covered));
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::End(ref e) => match e.local_name().as_ref() {
                "sourcefile" => current = None,
                "package" => package.clear(),
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    if !saw_root {
        return Err(CoverageError::Xml("no <report> root element".into()));
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_condition_coverage() {
        assert_eq!(condition_coverage("50% (1/2)"), Some((1, 2)));
        assert_eq!(condition_coverage("100%"), None);
    }
}
