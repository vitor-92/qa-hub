//! Each coverage format, sniffing, discovery and explicit files.

use qa_hub_repo_analyzer::coverage::{CoverageMetric, FileCoverage};
use qa_hub_repo_analyzer::{CoverageError, CoverageFormat, Options, analyze, parse_coverage};

use crate::{repo, run};

fn file<'a>(files: &'a [FileCoverage], path: &str) -> &'a FileCoverage {
    files.iter().find(|f| f.path == path).unwrap()
}

const LCOV: &str = "TN:
SF:src/cart.js
DA:1,1
DA:2,0
DA:3,4
BRDA:2,0,0,1
BRDA:2,0,1,-
LF:3
LH:2
end_of_record
SF:src/refunds.js
LF:10
LH:0
end_of_record
SF:src/cart.js
DA:2,1
end_of_record
";

#[test]
fn lcov_merges_records_and_uses_summaries_as_fallback() {
    let r = parse_coverage(LCOV.as_bytes(), None).unwrap();
    assert_eq!(r.format, CoverageFormat::Lcov);
    let cart = file(&r.files, "src/cart.js");
    assert_eq!(
        (cart.lines_found, cart.lines_hit),
        (3, 3),
        "line 2 is hit by the second record"
    );
    assert_eq!((cart.branches_found, cart.branches_hit), (Some(2), Some(1)));
    let refunds = file(&r.files, "src/refunds.js");
    assert_eq!((refunds.lines_found, refunds.lines_hit), (10, 0));
    assert_eq!((r.totals.lines_found, r.totals.lines_hit), (13, 3));
    assert_eq!(r.totals.line_percent, Some(23.08));
    assert_eq!(r.totals.branch_percent, Some(50.0));
}

const COBERTURA: &str = r#"<?xml version="1.0" ?>
<!DOCTYPE coverage SYSTEM "http://cobertura.sourceforge.net/xml/coverage-04.dtd">
<coverage line-rate="0.5" branch-rate="0.5" version="1.9">
  <sources><source>/build/app</source></sources>
  <packages>
    <package name="app">
      <classes>
        <class name="Cart" filename="app/cart.py" line-rate="0.66">
          <methods>
            <method name="add" signature="()">
              <lines><line number="99" hits="1"/></lines>
            </method>
          </methods>
          <lines>
            <line number="1" hits="1"/>
            <line number="2" hits="0" branch="true" condition-coverage="50% (1/2)"/>
            <line number="3" hits="3"/>
          </lines>
        </class>
        <class name="Empty" filename="app/empty.py" line-rate="1"/>
      </classes>
    </package>
  </packages>
</coverage>
"#;

#[test]
fn cobertura_ignores_method_lines_and_counts_conditions() {
    let r = parse_coverage(COBERTURA.as_bytes(), None).unwrap();
    assert_eq!(r.format, CoverageFormat::Cobertura);
    let cart = file(&r.files, "app/cart.py");
    assert_eq!((cart.lines_found, cart.lines_hit), (3, 2));
    assert_eq!((cart.branches_found, cart.branches_hit), (Some(2), Some(1)));
    assert_eq!(
        r.files.len(),
        1,
        "a class with no lines has nothing to report"
    );
}

const JACOCO: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<!DOCTYPE report PUBLIC "-//JACOCO//DTD Report 1.1//EN" "report.dtd">
<report name="shop">
  <sessioninfo id="x" start="1" dump="2"/>
  <package name="com/acme/shop">
    <class name="com/acme/shop/Cart" sourcefilename="Cart.java"/>
    <sourcefile name="Cart.java">
      <line nr="3" mi="0" ci="3" mb="0" cb="0"/>
      <line nr="5" mi="2" ci="0" mb="1" cb="1"/>
      <counter type="LINE" missed="1" covered="1"/>
    </sourcefile>
  </package>
</report>
"#;

#[test]
fn jacoco_joins_package_and_source_file() {
    let r = parse_coverage(JACOCO.as_bytes(), None).unwrap();
    assert_eq!(r.format, CoverageFormat::Jacoco);
    let cart = file(&r.files, "com/acme/shop/Cart.java");
    assert_eq!((cart.lines_found, cart.lines_hit), (2, 1));
    assert_eq!((cart.branches_found, cart.branches_hit), (Some(2), Some(1)));
}

const GO_COVER: &str = "mode: set
shop/cart.go:3.24,5.2 2 1
shop/cart.go:7.24,9.2 3 0
shop/stock.go:3.20,4.2 1 0
shop/cart.go:7.24,9.2 3 1
";

#[test]
fn go_coverprofile_counts_statements_and_merges_blocks() {
    let r = parse_coverage(GO_COVER.as_bytes(), None).unwrap();
    assert_eq!(r.format, CoverageFormat::GoCoverprofile);
    assert_eq!(r.metric, CoverageMetric::Statements);
    let cart = file(&r.files, "shop/cart.go");
    assert_eq!(
        (cart.lines_found, cart.lines_hit),
        (5, 5),
        "the repeated block was hit in a later run"
    );
    assert_eq!(file(&r.files, "shop/stock.go").lines_hit, 0);
    assert_eq!(r.totals.branches_found, None);
}

const ISTANBUL_SUMMARY: &str = r#"{
  "total": {"lines": {"total": 12, "covered": 6, "skipped": 0, "pct": 50}},
  "/ci/work/src/cart.js": {
    "lines": {"total": 10, "covered": 6, "skipped": 0, "pct": 60},
    "branches": {"total": 4, "covered": 1, "skipped": 0, "pct": 25}
  },
  "/ci/work/src/refunds.js": {"lines": {"total": 2, "covered": 0, "skipped": 0, "pct": 0}}
}"#;

const ISTANBUL_FINAL: &str = r#"{
  "/ci/work/src/cart.js": {
    "path": "/ci/work/src/cart.js",
    "statementMap": {
      "0": {"start": {"line": 1, "column": 0}, "end": {"line": 1, "column": 10}},
      "1": {"start": {"line": 1, "column": 12}, "end": {"line": 1, "column": 20}},
      "2": {"start": {"line": 4, "column": 2}, "end": {"line": 4, "column": 9}}
    },
    "fnMap": {},
    "branchMap": {"0": {"type": "if"}},
    "s": {"0": 1, "1": 0, "2": 0},
    "f": {},
    "b": {"0": [2, 0]}
  }
}"#;

#[test]
fn istanbul_summary_and_final() {
    let summary = parse_coverage(ISTANBUL_SUMMARY.as_bytes(), None).unwrap();
    assert_eq!(summary.format, CoverageFormat::IstanbulSummary);
    assert_eq!(summary.files.len(), 2, "the total entry is not a file");
    assert_eq!(
        (summary.totals.lines_found, summary.totals.lines_hit),
        (12, 6)
    );
    assert_eq!(summary.totals.branches_found, Some(4));

    let fin = parse_coverage(ISTANBUL_FINAL.as_bytes(), None).unwrap();
    assert_eq!(fin.format, CoverageFormat::IstanbulFinal);
    let cart = file(&fin.files, "/ci/work/src/cart.js");
    assert_eq!(
        (cart.lines_found, cart.lines_hit),
        (2, 1),
        "two statements share line 1"
    );
    assert_eq!((cart.branches_found, cart.branches_hit), (Some(2), Some(1)));
}

#[test]
fn bad_input_is_an_error_not_a_panic() {
    assert!(matches!(
        parse_coverage(b"hello", None),
        Err(CoverageError::UnknownFormat)
    ));
    assert!(matches!(
        parse_coverage(
            b"<coverage><class filename=\"a\"><line",
            Some(CoverageFormat::Cobertura)
        ),
        Err(CoverageError::Xml(_))
    ));
    assert!(matches!(
        parse_coverage(b"[1,2]", Some(CoverageFormat::IstanbulSummary)),
        Err(CoverageError::Json(_))
    ));
    assert!(matches!(
        parse_coverage(b"mode: set\nshop/a.go:1.1,2.2 x 1\n", None),
        Err(CoverageError::Malformed { line: 2, .. })
    ));
    assert!(matches!(
        parse_coverage(b"SF:a.js\nDA:x,1\n", Some(CoverageFormat::Lcov)),
        Err(CoverageError::Malformed { line: 2, .. })
    ));
}

#[test]
fn discovers_ignored_reports_and_relativizes_paths() {
    let dir = repo(&[
        (".gitignore", "coverage/\n"),
        ("src/cart.js", "export const a = 1;\n"),
        ("coverage/lcov.info", LCOV),
        ("coverage.out", GO_COVER),
    ]);
    // Absolute paths under the root become relative.
    let root = dir.path().canonicalize().unwrap();
    let root = root.to_string_lossy().replace('\\', "/");
    let root = root.strip_prefix("//?/").unwrap_or(&root).to_string();
    let summary = ISTANBUL_SUMMARY.replace("/ci/work", &root);
    std::fs::write(dir.path().join("coverage/coverage-summary.json"), summary).unwrap();

    let r = run(&dir);
    let sources: Vec<_> = r
        .coverage
        .iter()
        .map(|c| c.source.as_deref().unwrap())
        .collect();
    assert_eq!(
        sources,
        [
            "coverage.out",
            "coverage/coverage-summary.json",
            "coverage/lcov.info"
        ]
    );
    let summary = &r.coverage[1];
    let paths: Vec<_> = summary.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["src/cart.js", "src/refunds.js"]);

    let off = analyze(
        dir.path(),
        &Options {
            discover_coverage: false,
            ..Options::default()
        },
    )
    .unwrap();
    assert!(off.coverage.is_empty());
}

#[test]
fn explicit_coverage_files_and_their_errors() {
    let reports = tempfile::tempdir().unwrap();
    let jacoco = reports.path().join("report.xml");
    std::fs::write(&jacoco, JACOCO).unwrap();
    let bad = reports.path().join("bad.txt");
    std::fs::write(&bad, "nonsense").unwrap();
    let dir = repo(&[("src/a.js", "export const a = 1;\n")]);

    let r = analyze(
        dir.path(),
        &Options {
            coverage_files: vec![(jacoco, Some(CoverageFormat::Jacoco))],
            ..Options::default()
        },
    )
    .unwrap();
    assert_eq!(r.coverage.len(), 1);
    assert_eq!(r.coverage[0].format, CoverageFormat::Jacoco);

    let err = analyze(
        dir.path(),
        &Options {
            coverage_files: vec![(bad, None)],
            ..Options::default()
        },
    )
    .unwrap_err();
    assert!(
        err.to_string().contains("unrecognized coverage format"),
        "{err}"
    );
}

#[test]
fn unparseable_discovered_reports_are_warnings() {
    let dir = repo(&[("lcov.info", "this is not lcov\n")]);
    let r = run(&dir);
    assert!(r.coverage.is_empty());
    assert_eq!(r.warnings.len(), 1, "{:?}", r.warnings);
}
