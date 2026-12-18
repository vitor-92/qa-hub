//! The `qa-analyze` binary: output and exit codes.

use std::process::Command;

use serde_json::Value;

use crate::repo;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_qa-analyze"))
}

#[test]
fn json_output_has_the_stable_top_level_shape() {
    let dir = repo(&[
        ("src/a.js", "export const a = 1;\n"),
        (
            "src/a.test.js",
            "test('a', () => { expect(1).toBe(1); });\n",
        ),
    ]);
    let out = bin().arg(dir.path()).arg("--json").output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["schemaVersion"], 1);
    assert_eq!(json["analyzerVersion"], env!("CARGO_PKG_VERSION"));
    let keys: Vec<_> = json.as_object().unwrap().keys().cloned().collect();
    for key in [
        "schemaVersion",
        "analyzerVersion",
        "root",
        "elapsedMs",
        "summary",
        "languages",
        "tests",
        "frameworks",
        "tooling",
        "testCommands",
        "ci",
        "smells",
        "untestedModules",
        "coverage",
        "warnings",
    ] {
        assert!(keys.contains(&key.to_string()), "missing {key}");
    }
    assert_eq!(json["summary"]["testCases"], 1);
    assert_eq!(json["tests"]["byLevel"][0]["level"], "unit");
}

#[test]
fn human_summary_by_default() {
    let dir = repo(&[("a.test.js", "test('a', () => { setTimeout(done, 1); });\n")]);
    let out = bin().arg(dir.path()).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.starts_with("qa-analyze "), "{text}");
    assert!(text.contains("Tests: 1 files, 1 cases"), "{text}");
    assert!(text.contains("fixedWait a.test.js:1"), "{text}");
}

#[test]
fn exit_codes() {
    let usage = bin().output().unwrap();
    assert_eq!(usage.status.code(), Some(2));
    let unknown = bin().args([".", "--frobnicate"]).output().unwrap();
    assert_eq!(unknown.status.code(), Some(2));
    let bad_format = bin()
        .args([".", "--coverage", "x", "--coverage-format", "nope"])
        .output()
        .unwrap();
    assert_eq!(bad_format.status.code(), Some(2));

    let missing = bin().arg("definitely/not/here").output().unwrap();
    assert_eq!(missing.status.code(), Some(1));
    let dir = repo(&[("bad.info", "nonsense")]);
    let bad_report = bin()
        .arg(dir.path())
        .arg("--coverage")
        .arg(dir.path().join("bad.info"))
        .output()
        .unwrap();
    assert_eq!(bad_report.status.code(), Some(1));

    let help = bin().arg("--help").output().unwrap();
    assert_eq!(help.status.code(), Some(0));
}
