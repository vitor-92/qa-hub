//! Integration tests: small fixture repositories built in temp directories.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod ci;
mod cli;
mod coverage;
mod ecosystems;
mod smells;
mod walk;

use std::path::Path;

use qa_hub_repo_analyzer::{Options, Report, TestFile, analyze};
use tempfile::TempDir;

/// Writes `files` (path, content) under a fresh temp directory.
pub fn repo(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    write_files(dir.path(), files);
    dir
}

pub fn write_files(root: &Path, files: &[(&str, &str)]) {
    for (rel, content) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
}

pub fn run(dir: &TempDir) -> Report {
    analyze(dir.path(), &Options::default()).unwrap()
}

pub fn test_file<'a>(report: &'a Report, path: &str) -> &'a TestFile {
    report
        .tests
        .files
        .iter()
        .find(|f| f.path == path)
        .unwrap_or_else(|| panic!("{path} is not a test file; got {:?}", paths(report)))
}

pub fn paths(report: &Report) -> Vec<&str> {
    report.tests.files.iter().map(|f| f.path.as_str()).collect()
}

pub fn untested(report: &Report) -> Vec<&str> {
    report
        .untested_modules
        .items
        .iter()
        .map(|m| m.path.as_str())
        .collect()
}

pub fn framework_names(report: &Report) -> Vec<&str> {
    report.frameworks.iter().map(|f| f.name.as_str()).collect()
}

pub fn tool_names(report: &Report) -> Vec<&str> {
    report.tooling.iter().map(|t| t.name.as_str()).collect()
}
