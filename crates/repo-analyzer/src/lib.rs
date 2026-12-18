//! Fast, deterministic, static inventory of a repository's tests.
//!
//! [`analyze`] walks a checkout without executing anything from it and
//! reports languages, test files and cases per level, frameworks and tooling,
//! CI test steps, heuristic test smells, likely untested modules and any
//! coverage reports found. The QA Hub agents use the result as verifiable
//! facts before the model reads the code.
//!
//! ```no_run
//! use qa_hub_repo_analyzer::{analyze, Options};
//!
//! let report = analyze(std::path::Path::new("."), &Options::default())?;
//! println!("{} test cases", report.summary.test_cases);
//! # Ok::<(), qa_hub_repo_analyzer::Error>(())
//! ```

mod ci;
pub mod coverage;
mod error;
mod lang;
mod manifests;
mod mapping;
pub mod model;
mod render;
mod scan;
mod smells;
mod testfiles;
mod walk;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Instant;

use rayon::prelude::*;

pub use coverage::{CoverageError, CoverageFormat, CoverageReport, parse_coverage};
pub use error::Error;
pub use model::*;
pub use render::render_summary;

use lang::{Language, LineCount};
use walk::{Entry, ReadOutcome};

/// Analysis settings. `Default` suits a typical repository.
#[derive(Debug, Clone)]
pub struct Options {
    /// Files larger than this are skipped. Default 1 MiB.
    pub max_file_size: u64,
    /// Coverage reports larger than this are skipped. Default 32 MiB.
    pub max_coverage_size: u64,
    /// Coverage reports to parse, with an optional format; read as given,
    /// so they may live outside the root. A failure here is an error.
    pub coverage_files: Vec<(PathBuf, Option<CoverageFormat>)>,
    /// Look for coverage reports at well-known paths inside the root.
    pub discover_coverage: bool,
    /// Longest list of likely untested modules. `total` still counts all.
    pub max_untested: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            max_file_size: 1024 * 1024,
            max_coverage_size: 32 * 1024 * 1024,
            coverage_files: Vec::new(),
            discover_coverage: true,
            max_untested: 50,
        }
    }
}

struct Patterns {
    tests: testfiles::TestPatterns,
    smells: smells::SmellPatterns,
    manifests: manifests::ManifestPatterns,
    ci: ci::CiPatterns,
}

impl Patterns {
    fn compile() -> Result<Self, regex::Error> {
        Ok(Self {
            tests: testfiles::TestPatterns::compile()?,
            smells: smells::SmellPatterns::compile()?,
            manifests: manifests::ManifestPatterns::compile()?,
            ci: ci::CiPatterns::compile()?,
        })
    }
}

static PATTERNS: LazyLock<Result<Patterns, String>> =
    LazyLock::new(|| Patterns::compile().map_err(|e| e.to_string()));

fn patterns() -> Result<&'static Patterns, Error> {
    PATTERNS.as_ref().map_err(|e| Error::Pattern(e.clone()))
}

/// Coverage report locations tried even when ignored by `.gitignore`, since
/// that is where they usually are.
const COVERAGE_CANDIDATES: &[&str] = &[
    "lcov.info",
    "coverage/lcov.info",
    "coverage/coverage-summary.json",
    "coverage/coverage-final.json",
    "coverage/cobertura-coverage.xml",
    "coverage/cobertura.xml",
    "coverage.xml",
    "cobertura.xml",
    "coverage.out",
    "cover.out",
    "target/site/jacoco/jacoco.xml",
    "build/reports/jacoco/test/jacocoTestReport.xml",
    "target/coverage/lcov.info",
    "target/llvm-cov/lcov.info",
];

/// What one file contributed.
#[derive(Default)]
struct FileResult {
    lang: Option<Language>,
    lines: LineCount,
    test: Option<TestFile>,
    inline_modules: usize,
    smells: Vec<Smell>,
    /// Module keys a test file points at.
    references: Vec<String>,
    framework: Option<&'static str>,
    /// Kept for manifest and CI processing.
    text: Option<String>,
    skipped: Option<ReadOutcome>,
}

/// Analyzes the repository at `root`.
pub fn analyze(root: &Path, options: &Options) -> Result<Report, Error> {
    let started = Instant::now();
    let p = patterns()?;
    let canonical = match root.canonicalize() {
        Ok(path) => path,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(Error::RootNotFound(root.to_path_buf()));
        }
        Err(source) => {
            return Err(Error::Io {
                path: root.to_path_buf(),
                source,
            });
        }
    };
    if !canonical.is_dir() {
        return Err(Error::RootNotDirectory(root.to_path_buf()));
    }

    let walked = walk::walk(&canonical);
    let mut warnings = walked.warnings;
    let mut skipped = walked.skipped;

    let results: Vec<(&Entry, FileResult)> = walked
        .entries
        .par_iter()
        .map(|entry| (entry, process(&canonical, entry, options, p)))
        .collect();

    let mut summary = Summary {
        files_seen: walked.entries.len(),
        ..Summary::default()
    };
    let mut languages: BTreeMap<&'static str, LanguageStats> = BTreeMap::new();
    let mut test_files = Vec::new();
    let mut inline_modules = 0;
    let mut all_smells = Vec::new();
    let mut collector = manifests::Collector::default();
    let mut file_frameworks: BTreeMap<(&'static str, &'static str), usize> = BTreeMap::new();
    let mut ci_files = Vec::new();
    let mut sources = Vec::new();
    let mut test_keys = std::collections::BTreeSet::new();
    let mut discovered_coverage = Vec::new();

    for (entry, result) in results {
        let rel = entry.rel.as_str();
        collector.config_file(rel);
        if options.discover_coverage && CoverageFormat::from_file_name(rel).is_some() {
            discovered_coverage.push(rel.to_string());
        }
        if let Some(outcome) = result.skipped {
            match outcome {
                ReadOutcome::TooLarge => skipped.too_large += 1,
                ReadOutcome::Binary => skipped.binary += 1,
                ReadOutcome::Symlink => skipped.symlink += 1,
                ReadOutcome::OutsideRoot => skipped.outside_root += 1,
                ReadOutcome::Unreadable(err) => {
                    skipped.unreadable += 1;
                    warnings.push(format!("{rel}: {err}"));
                }
                ReadOutcome::Text(_) => {}
            }
            continue;
        }
        if result.lang.is_none() && result.text.is_none() {
            continue;
        }
        summary.files_scanned += 1;

        if let Some(text) = &result.text {
            collector.manifest(rel, text, &p.manifests);
            if let Some(provider) = ci::provider(rel) {
                ci_files.push(ci::analyze(
                    rel,
                    provider,
                    text,
                    &p.ci,
                    &p.manifests.test_command,
                ));
            }
        }
        let Some(lang) = result.lang else { continue };

        let stats = languages
            .entry(lang.name())
            .or_insert_with(|| LanguageStats {
                name: lang.name().to_string(),
                files: 0,
                lines: 0,
                code_lines: 0,
            });
        stats.files += 1;
        stats.lines += result.lines.lines;
        stats.code_lines += result.lines.code;

        inline_modules += result.inline_modules;
        all_smells.extend(result.smells);
        if let Some(name) = result.framework {
            *file_frameworks.entry((name, ecosystem(lang))).or_default() += 1;
        }
        match result.test {
            Some(test) => {
                if !test.inline {
                    test_keys.insert(testfiles::test_subject_key(rel));
                }
                test_keys.extend(result.references);
                if test.inline {
                    // A module with its own tests is tested; it is also source.
                    summary.source_files += 1;
                    test_keys.extend(testfiles::module_keys(rel));
                }
                test_files.push(test);
            }
            None => {
                if lang.is_testable_source() {
                    summary.source_files += 1;
                    sources.push(mapping::Source {
                        rel: rel.to_string(),
                        language: lang.name(),
                        code_lines: result.lines.code,
                    });
                }
            }
        }
    }

    for ((name, eco), count) in file_frameworks {
        let noun = if count == 1 { "file" } else { "files" };
        collector.add_framework(name, eco, format!("used in {count} test {noun}"));
    }
    for file in &ci_files {
        for cmd in &file.test_commands {
            collector.add_command(cmd.clone());
        }
        if file.uploads_coverage {
            collector.add_tool(
                "coverage upload in CI",
                ToolCategory::Coverage,
                file.path.clone(),
            );
        }
    }
    let (frameworks, tooling, test_commands) = collector.finish();

    let untested_modules = mapping::untested(&sources, &test_keys, options.max_untested);

    let mut coverage = Vec::new();
    for (path, hint) in &options.coverage_files {
        let bytes =
            walk::read_limited(path, options.max_coverage_size).map_err(|reason| Error::Io {
                path: path.clone(),
                source: std::io::Error::other(reason),
            })?;
        let hint = hint.or_else(|| CoverageFormat::from_file_name(&path.to_string_lossy()));
        let mut report = parse_coverage(&bytes, hint).map_err(|source| Error::Coverage {
            path: path.clone(),
            source,
        })?;
        report.source = Some(path.to_string_lossy().replace('\\', "/"));
        coverage.push(report);
    }
    if options.discover_coverage {
        let mut candidates: Vec<String> =
            COVERAGE_CANDIDATES.iter().map(|s| s.to_string()).collect();
        candidates.extend(discovered_coverage);
        candidates.sort();
        candidates.dedup();
        for rel in candidates {
            let abs = canonical.join(&rel);
            if std::fs::symlink_metadata(&abs).is_err() {
                continue;
            }
            let bytes = match walk::read_bytes_confined(&canonical, &abs, options.max_coverage_size)
            {
                Ok(bytes) => bytes,
                Err(reason) => {
                    warnings.push(format!("coverage {rel}: {reason}"));
                    continue;
                }
            };
            match parse_coverage(&bytes, CoverageFormat::from_file_name(&rel)) {
                Ok(mut report) => {
                    report.source = Some(rel);
                    coverage.push(report);
                }
                Err(err) => warnings.push(format!("coverage {rel}: {err}")),
            }
        }
    }
    let root_prefix = path_prefix(&canonical);
    for report in &mut coverage {
        for file in &mut report.files {
            file.path = relativize(&file.path, &root_prefix);
        }
        report.files.sort_by(|a, b| a.path.cmp(&b.path));
    }

    let mut by_level: BTreeMap<TestLevel, LevelCount> = BTreeMap::new();
    for test in &test_files {
        let entry = by_level.entry(test.level).or_insert(LevelCount {
            level: test.level,
            test_files: 0,
            test_cases: 0,
        });
        entry.test_files += 1;
        entry.test_cases += test.cases;
    }

    all_smells.sort_by(|a, b| (&a.path, a.line, a.kind).cmp(&(&b.path, b.line, b.kind)));
    warnings.sort();
    ci_files.sort_by(|a, b| a.path.cmp(&b.path));
    let mut providers: Vec<CiProvider> = ci_files.iter().map(|f| f.provider).collect();
    providers.sort();
    providers.dedup();

    summary.files_skipped = skipped;
    summary.test_files = test_files.len();
    summary.test_cases = test_files.iter().map(|t| t.cases).sum();
    summary.smells = all_smells.len();
    summary.untested_modules = untested_modules.total;

    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    Ok(Report {
        schema_version: SCHEMA_VERSION,
        analyzer_version: ANALYZER_VERSION.to_string(),
        root: root.to_string_lossy().replace('\\', "/"),
        elapsed_ms,
        summary,
        languages: languages.into_values().collect(),
        tests: TestInventory {
            by_level: by_level.into_values().collect(),
            inline_test_modules: inline_modules,
            files: test_files,
        },
        frameworks,
        tooling,
        test_commands,
        ci: CiReport {
            runs_tests: ci_files.iter().any(|f| f.runs_tests),
            providers,
            files: ci_files,
        },
        smells: all_smells,
        untested_modules,
        coverage,
        warnings,
    })
}

fn ecosystem(lang: Language) -> &'static str {
    use Language::*;
    match lang {
        JavaScript | TypeScript => "JavaScript",
        Java | Kotlin | Groovy | Scala => "JVM",
        CSharp | FSharp => ".NET",
        other => other.name(),
    }
}

/// Reads and analyzes one file.
fn process(root: &Path, entry: &Entry, options: &Options, p: &Patterns) -> FileResult {
    let rel = entry.rel.as_str();
    let lang = Language::from_path(rel);
    let keep_text = manifests::is_manifest(rel) || ci::provider(rel).is_some();
    if lang.is_none() && !keep_text {
        return FileResult::default();
    }
    if entry.size > options.max_file_size {
        return FileResult {
            skipped: Some(ReadOutcome::TooLarge),
            ..FileResult::default()
        };
    }
    let text = match walk::read_confined(root, &entry.abs, options.max_file_size) {
        ReadOutcome::Text(text) => text,
        other => {
            return FileResult {
                skipped: Some(other),
                ..FileResult::default()
            };
        }
    };
    let mut result = FileResult {
        lang,
        ..FileResult::default()
    };
    if let Some(lang) = lang {
        result.lines = lang::count_lines(&text, lang.comment_style());
        analyze_code(rel, lang, &text, p, &mut result);
    }
    if keep_text {
        result.text = Some(text);
    }
    result
}

fn analyze_code(rel: &str, lang: Language, text: &str, p: &Patterns, out: &mut FileResult) {
    let kind = testfiles::classify_path(rel, lang);
    let cases = testfiles::find_cases(text, lang, &p.tests);
    let inline_modules = if lang == Language::Rust && kind == testfiles::PathKind::Other {
        testfiles::rust_test_modules(text, &p.tests)
    } else {
        0
    };
    let inline = inline_modules > 0 && !cases.is_empty();
    let is_test = match kind {
        testfiles::PathKind::TestByName => true,
        testfiles::PathKind::TestByDirectory => !cases.is_empty(),
        testfiles::PathKind::Other => inline,
    };
    out.inline_modules = inline_modules;
    if !is_test {
        return;
    }
    let (level, basis) = if inline {
        (TestLevel::Unit, LevelBasis::Convention)
    } else {
        testfiles::level(rel, lang, text, &p.tests)
    };
    let framework = testfiles::framework(rel, lang, text);
    out.framework = framework;
    out.references = testfiles::referenced_modules(rel, lang, text, &p.tests);
    out.smells = smells::detect(
        &smells::TestFileContext {
            rel,
            lang,
            text,
            level,
            cases: &cases,
        },
        &p.smells,
        &p.tests,
    );
    out.test = Some(TestFile {
        path: rel.to_string(),
        language: lang.name().to_string(),
        level,
        level_basis: basis,
        framework: framework.map(str::to_string),
        cases: cases.len(),
        inline,
    });
}

/// The root as a `/`-separated prefix, for matching absolute paths in
/// coverage reports.
fn path_prefix(root: &Path) -> String {
    let s = root.to_string_lossy().replace('\\', "/");
    let s = s.strip_prefix("//?/").unwrap_or(&s);
    format!("{}/", s.trim_end_matches('/'))
}

fn relativize(path: &str, root_prefix: &str) -> String {
    let path = path.replace('\\', "/");
    let matches = if cfg!(windows) {
        path.len() >= root_prefix.len()
            && path.is_char_boundary(root_prefix.len())
            && path[..root_prefix.len()].eq_ignore_ascii_case(root_prefix)
    } else {
        path.starts_with(root_prefix)
    };
    if matches {
        path[root_prefix.len()..].to_string()
    } else {
        path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_patterns_compile() {
        assert!(Patterns::compile().is_ok());
    }

    #[test]
    fn relativizes_coverage_paths_under_the_root() {
        let prefix = "/work/repo/";
        assert_eq!(relativize("/work/repo/src/a.js", prefix), "src/a.js");
        assert_eq!(relativize("src/a.js", prefix), "src/a.js");
        assert_eq!(relativize("/elsewhere/a.js", prefix), "/elsewhere/a.js");
    }
}
