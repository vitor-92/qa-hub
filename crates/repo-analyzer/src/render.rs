//! The short human-readable summary printed without `--json`.

use std::fmt::Write;

use crate::model::{CiProvider, Report, Severity};

const MAX_LISTED: usize = 10;

/// An enum's JSON name, so the text and the JSON use the same words.
fn json_name(value: impl serde::Serialize) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

fn provider_name(p: CiProvider) -> &'static str {
    match p {
        CiProvider::GithubActions => "GitHub Actions",
        CiProvider::GitlabCi => "GitLab CI",
        CiProvider::CircleCi => "CircleCI",
        CiProvider::AzurePipelines => "Azure Pipelines",
        CiProvider::Jenkins => "Jenkins",
        CiProvider::BitbucketPipelines => "Bitbucket Pipelines",
        CiProvider::TravisCi => "Travis CI",
    }
}

fn join_or_none(items: impl IntoIterator<Item = String>) -> String {
    let items: Vec<String> = items.into_iter().collect();
    if items.is_empty() {
        "none found".into()
    } else {
        items.join(", ")
    }
}

/// Renders a few lines a person can read at a glance.
pub fn render_summary(r: &Report) -> String {
    let mut out = String::new();
    let s = &r.summary;
    // Writing to a String cannot fail; the results are ignored on purpose.
    let _ = writeln!(
        out,
        "qa-analyze {}: {} ({} files seen, {} analyzed, {} ms)",
        r.analyzer_version, r.root, s.files_seen, s.files_scanned, r.elapsed_ms
    );
    let skipped = &s.files_skipped;
    let skipped_total = skipped.too_large
        + skipped.binary
        + skipped.symlink
        + skipped.outside_root
        + skipped.unreadable;
    if skipped_total > 0 {
        let _ = writeln!(
            out,
            "Skipped: {} too large, {} binary, {} symlinks, {} outside root, {} unreadable",
            skipped.too_large,
            skipped.binary,
            skipped.symlink,
            skipped.outside_root,
            skipped.unreadable
        );
    }

    let mut langs = r.languages.clone();
    langs.sort_by(|a, b| {
        b.code_lines
            .cmp(&a.code_lines)
            .then_with(|| a.name.cmp(&b.name))
    });
    let _ = writeln!(
        out,
        "Languages: {}",
        join_or_none(langs.iter().take(6).map(|l| format!(
            "{} ({} files, {} code lines)",
            l.name, l.files, l.code_lines
        )))
    );

    let levels = r.tests.by_level.iter().map(|l| {
        format!(
            "{} {} files/{} cases",
            l.level.as_str(),
            l.test_files,
            l.test_cases
        )
    });
    let _ = writeln!(
        out,
        "Tests: {} files, {} cases ({})",
        s.test_files,
        s.test_cases,
        join_or_none(levels)
    );
    if r.tests.inline_test_modules > 0 {
        let _ = writeln!(
            out,
            "  plus {} inline #[cfg(test)] modules",
            r.tests.inline_test_modules
        );
    }
    let _ = writeln!(
        out,
        "Frameworks: {}",
        join_or_none(r.frameworks.iter().map(|f| f.name.clone()))
    );
    let _ = writeln!(
        out,
        "Tooling: {}",
        join_or_none(r.tooling.iter().map(|t| t.name.clone()))
    );
    let ci = if r.ci.providers.is_empty() {
        "none found".to_string()
    } else {
        format!(
            "{}; runs tests: {}",
            r.ci.providers
                .iter()
                .map(|p| provider_name(*p))
                .collect::<Vec<_>>()
                .join(", "),
            if r.ci.runs_tests {
                "yes"
            } else {
                "no step found"
            }
        )
    };
    let _ = writeln!(out, "CI: {ci}");
    for cmd in r.test_commands.iter().take(5) {
        let _ = writeln!(out, "  test command: {}  [{}]", cmd.command, cmd.source);
    }

    let count = |sev: Severity| r.smells.iter().filter(|s| s.severity == sev).count();
    let _ = writeln!(
        out,
        "Smells: {} ({} high, {} medium, {} low)",
        r.smells.len(),
        count(Severity::High),
        count(Severity::Medium),
        count(Severity::Low)
    );
    let mut smells: Vec<_> = r.smells.iter().collect();
    smells.sort_by_key(|s| s.severity);
    for smell in smells.iter().take(MAX_LISTED) {
        let _ = writeln!(
            out,
            "  {} {} {}:{}  {}",
            json_name(smell.severity),
            json_name(smell.kind),
            smell.path,
            smell.line,
            smell.evidence
        );
    }

    let _ = writeln!(
        out,
        "Likely untested modules (name heuristic): {}",
        r.untested_modules.total
    );
    for module in r.untested_modules.items.iter().take(MAX_LISTED) {
        let _ = writeln!(out, "  {} ({} code lines)", module.path, module.code_lines);
    }

    for report in &r.coverage {
        let pct = report
            .totals
            .line_percent
            .map_or_else(|| "n/a".to_string(), |p| format!("{p}%"));
        let _ = writeln!(
            out,
            "Coverage: {} [{}] {} of {} ({} files)",
            report.source.as_deref().unwrap_or("-"),
            json_name(report.format),
            pct,
            json_name(report.metric),
            report.files.len()
        );
    }
    if !r.warnings.is_empty() {
        let _ = writeln!(out, "Warnings: {}", r.warnings.len());
    }
    out
}
