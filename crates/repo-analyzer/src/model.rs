//! The report: one stable, serializable document.
//!
//! Field names serialize as camelCase and enums as camelCase strings. Every
//! list is sorted so that two runs over the same tree produce the same bytes,
//! apart from `elapsedMs`.

use serde::{Deserialize, Serialize};

use crate::coverage::CoverageReport;

/// Version of the JSON document's shape. Bumped on breaking changes only.
pub const SCHEMA_VERSION: u32 = 1;

/// The analyzer's own version, from Cargo.
pub const ANALYZER_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub schema_version: u32,
    pub analyzer_version: String,
    /// The root as it was given, for display only.
    pub root: String,
    pub elapsed_ms: u64,
    pub summary: Summary,
    pub languages: Vec<LanguageStats>,
    pub tests: TestInventory,
    pub frameworks: Vec<Framework>,
    pub tooling: Vec<Tool>,
    pub test_commands: Vec<TestCommand>,
    pub ci: CiReport,
    pub smells: Vec<Smell>,
    pub untested_modules: UntestedModules,
    pub coverage: Vec<CoverageReport>,
    /// Problems that did not stop the analysis, such as an unreadable file.
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// Regular files listed by the walk, after ignore rules.
    pub files_seen: usize,
    /// Files read and analyzed: source, test, manifest and CI files.
    pub files_scanned: usize,
    pub files_skipped: SkippedFiles,
    /// Non-test files in a recognized programming language.
    pub source_files: usize,
    pub test_files: usize,
    pub test_cases: usize,
    pub smells: usize,
    pub untested_modules: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedFiles {
    pub too_large: usize,
    pub binary: usize,
    pub symlink: usize,
    pub outside_root: usize,
    pub unreadable: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguageStats {
    pub name: String,
    pub files: usize,
    pub lines: usize,
    /// Non-blank lines that are not only a comment. Approximate.
    pub code_lines: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TestLevel {
    Unit,
    Integration,
    /// End to end through a UI or a deployed system. The audit calls it `ui`.
    E2e,
}

impl TestLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unit => "unit",
            Self::Integration => "integration",
            Self::E2e => "e2e",
        }
    }
}

/// Why a test file got its level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LevelBasis {
    /// A directory or file name such as `e2e/` or `*.integration.test.ts`.
    Path,
    /// An import or API such as `@playwright/test` or `cy.visit`.
    Content,
    /// An ecosystem convention, such as Rust's `tests/` directory.
    Convention,
    /// Nothing pointed elsewhere, so unit.
    Default,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestFile {
    pub path: String,
    pub language: String,
    pub level: TestLevel,
    pub level_basis: LevelBasis,
    /// Framework seen in the file itself (imports, attributes), if any.
    pub framework: Option<String>,
    pub cases: usize,
    /// True for a source file that carries its own tests, such as a Rust
    /// module with `#[cfg(test)]`.
    pub inline: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LevelCount {
    pub level: TestLevel,
    pub test_files: usize,
    pub test_cases: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestInventory {
    /// One entry per level that has tests, in the order unit, integration, e2e.
    pub by_level: Vec<LevelCount>,
    /// Rust `#[cfg(test)]` modules.
    pub inline_test_modules: usize,
    pub files: Vec<TestFile>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Framework {
    pub name: String,
    pub ecosystem: String,
    /// Where it was seen: `package.json (devDependencies)`, `imports in 3 test files`.
    pub evidence: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ToolCategory {
    Coverage,
    Linter,
    Formatter,
    TypeChecker,
    Mutation,
    PreCommit,
    TestRunner,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tool {
    pub name: String,
    pub category: ToolCategory,
    pub evidence: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestCommand {
    pub command: String,
    /// `package.json#scripts.test`, `.github/workflows/ci.yml:23`, `Makefile:4`.
    pub source: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CiProvider {
    GithubActions,
    GitlabCi,
    CircleCi,
    AzurePipelines,
    Jenkins,
    BitbucketPipelines,
    TravisCi,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CiFile {
    pub provider: CiProvider,
    pub path: String,
    /// Events that trigger the workflow, for GitHub Actions only.
    pub triggers: Vec<String>,
    /// Whether a step looks like it runs tests. A heuristic over run steps.
    pub runs_tests: bool,
    pub test_commands: Vec<TestCommand>,
    /// Coverage upload actions or flags seen in the file.
    pub uploads_coverage: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CiReport {
    pub providers: Vec<CiProvider>,
    /// True if any CI file looks like it runs tests.
    pub runs_tests: bool,
    pub files: Vec<CiFile>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SmellKind {
    /// A fixed sleep or timeout used to wait for something.
    FixedWait,
    /// `.only`, `fit`, `fdescribe`: the rest of the suite silently stops running.
    FocusedTest,
    /// `.skip`, `xit`, `@Disabled`, `#[ignore]`, `t.Skip`.
    SkippedTest,
    /// Randomness without a seed or a fake.
    UncontrolledRandomness,
    /// Wall clock reads without a fake clock.
    UncontrolledTime,
    /// A catch block with nothing but comments: the exception is swallowed.
    EmptyCatch,
    /// A test with no recognizable assertion.
    NoAssertion,
    /// A call to a real host from a unit test.
    RealNetworkCall,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Severity {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Confidence {
    High,
    Medium,
    Low,
}

/// The `RepoAudit` finding category this smell supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditCategory {
    FlakyTest,
    VacuousTest,
    TestShape,
    Pipeline,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Smell {
    pub kind: SmellKind,
    pub severity: Severity,
    pub confidence: Confidence,
    pub audit_category: AuditCategory,
    pub path: String,
    /// 1-based.
    pub line: usize,
    /// The source line, trimmed and cut to about 160 characters.
    pub evidence: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UntestedModule {
    pub path: String,
    pub language: String,
    pub code_lines: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UntestedModules {
    /// Always `true`: this list is a name-based guess, not a coverage fact.
    pub heuristic: bool,
    pub method: String,
    /// All modules without a match, before `items` was truncated.
    pub total: usize,
    /// Largest first.
    pub items: Vec<UntestedModule>,
}
