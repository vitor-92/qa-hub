//! Test frameworks, tooling and test commands, from manifests and config
//! files.
//!
//! `package.json` is parsed as JSON. Other manifests (TOML, XML, Gradle,
//! Gemfile) are matched with patterns: a dependency name is enough to say a
//! tool is in use, and it avoids a parser per format.

use std::collections::{BTreeMap, BTreeSet};

use regex::Regex;
use serde_json::Value;

use crate::model::{Framework, TestCommand, Tool, ToolCategory};

/// What a manifest entry is evidence of.
#[derive(Debug, Clone, Copy)]
enum Finding {
    Framework(&'static str),
    Tool(ToolCategory),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ManifestKind {
    PackageJson,
    Python,
    Cargo,
    GoMod,
    Jvm,
    DotNet,
    Gemfile,
    Composer,
    Make,
}

struct Rule {
    kinds: &'static [ManifestKind],
    re: Regex,
    name: &'static str,
    finding: Finding,
}

pub struct ManifestPatterns {
    rules: Vec<Rule>,
    pub test_command: Regex,
}

const JS: &str = "JavaScript";
const PY: &str = "Python";
const RS: &str = "Rust";
const GO: &str = "Go";
const JVM: &str = "JVM";
const NET: &str = ".NET";
const RB: &str = "Ruby";
const PHP: &str = "PHP";

/// npm dependency name -> finding. Exact names, or a prefix ending in `/`.
const NPM_DEPS: &[(&str, &str, Finding)] = &[
    ("jest", "Jest", Finding::Framework(JS)),
    ("vitest", "Vitest", Finding::Framework(JS)),
    ("mocha", "Mocha", Finding::Framework(JS)),
    ("jasmine", "Jasmine", Finding::Framework(JS)),
    ("ava", "AVA", Finding::Framework(JS)),
    ("tap", "node-tap", Finding::Framework(JS)),
    ("uvu", "uvu", Finding::Framework(JS)),
    ("karma", "Karma", Finding::Framework(JS)),
    ("@playwright/test", "Playwright", Finding::Framework(JS)),
    ("playwright", "Playwright", Finding::Framework(JS)),
    ("cypress", "Cypress", Finding::Framework(JS)),
    ("puppeteer", "Puppeteer", Finding::Framework(JS)),
    ("webdriverio", "WebdriverIO", Finding::Framework(JS)),
    ("@wdio/cli", "WebdriverIO", Finding::Framework(JS)),
    ("@cucumber/cucumber", "Cucumber", Finding::Framework(JS)),
    (
        "@testing-library/",
        "Testing Library",
        Finding::Framework(JS),
    ),
    ("supertest", "supertest", Finding::Framework(JS)),
    ("chai", "Chai", Finding::Framework(JS)),
    ("sinon", "Sinon", Finding::Framework(JS)),
    ("nock", "nock", Finding::Framework(JS)),
    ("msw", "MSW", Finding::Framework(JS)),
    ("fast-check", "fast-check", Finding::Framework(JS)),
    ("nyc", "nyc", Finding::Tool(ToolCategory::Coverage)),
    ("c8", "c8", Finding::Tool(ToolCategory::Coverage)),
    (
        "@vitest/coverage-v8",
        "Vitest coverage (v8)",
        Finding::Tool(ToolCategory::Coverage),
    ),
    (
        "@vitest/coverage-istanbul",
        "Vitest coverage (istanbul)",
        Finding::Tool(ToolCategory::Coverage),
    ),
    (
        "istanbul",
        "Istanbul",
        Finding::Tool(ToolCategory::Coverage),
    ),
    ("eslint", "ESLint", Finding::Tool(ToolCategory::Linter)),
    ("oxlint", "oxlint", Finding::Tool(ToolCategory::Linter)),
    ("xo", "XO", Finding::Tool(ToolCategory::Linter)),
    ("standard", "standard", Finding::Tool(ToolCategory::Linter)),
    (
        "stylelint",
        "Stylelint",
        Finding::Tool(ToolCategory::Linter),
    ),
    (
        "@biomejs/biome",
        "Biome",
        Finding::Tool(ToolCategory::Linter),
    ),
    (
        "prettier",
        "Prettier",
        Finding::Tool(ToolCategory::Formatter),
    ),
    (
        "typescript",
        "TypeScript",
        Finding::Tool(ToolCategory::TypeChecker),
    ),
    (
        "@stryker-mutator/core",
        "Stryker",
        Finding::Tool(ToolCategory::Mutation),
    ),
    ("husky", "Husky", Finding::Tool(ToolCategory::PreCommit)),
    (
        "lint-staged",
        "lint-staged",
        Finding::Tool(ToolCategory::PreCommit),
    ),
    (
        "lefthook",
        "Lefthook",
        Finding::Tool(ToolCategory::PreCommit),
    ),
];

/// Config files whose presence is evidence on its own. Matched against the
/// file name; a trailing `*` matches any suffix.
const CONFIG_FILES: &[(&str, &str, Finding)] = &[
    ("jest.config.*", "Jest", Finding::Framework(JS)),
    ("vitest.config.*", "Vitest", Finding::Framework(JS)),
    ("vitest.workspace.*", "Vitest", Finding::Framework(JS)),
    ("playwright.config.*", "Playwright", Finding::Framework(JS)),
    ("cypress.config.*", "Cypress", Finding::Framework(JS)),
    ("cypress.json", "Cypress", Finding::Framework(JS)),
    (".mocharc*", "Mocha", Finding::Framework(JS)),
    ("karma.conf.*", "Karma", Finding::Framework(JS)),
    ("pytest.ini", "pytest", Finding::Framework(PY)),
    ("conftest.py", "pytest", Finding::Framework(PY)),
    ("phpunit.xml*", "PHPUnit", Finding::Framework(PHP)),
    (".rspec", "RSpec", Finding::Framework(RB)),
    (".eslintrc*", "ESLint", Finding::Tool(ToolCategory::Linter)),
    (
        "eslint.config.*",
        "ESLint",
        Finding::Tool(ToolCategory::Linter),
    ),
    ("biome.json*", "Biome", Finding::Tool(ToolCategory::Linter)),
    (
        ".prettierrc*",
        "Prettier",
        Finding::Tool(ToolCategory::Formatter),
    ),
    (
        "prettier.config.*",
        "Prettier",
        Finding::Tool(ToolCategory::Formatter),
    ),
    (
        "tsconfig.json",
        "TypeScript",
        Finding::Tool(ToolCategory::TypeChecker),
    ),
    (".nycrc*", "nyc", Finding::Tool(ToolCategory::Coverage)),
    (
        "codecov.yml",
        "Codecov",
        Finding::Tool(ToolCategory::Coverage),
    ),
    (
        ".codecov.yml",
        "Codecov",
        Finding::Tool(ToolCategory::Coverage),
    ),
    (
        ".coveragerc",
        "coverage.py",
        Finding::Tool(ToolCategory::Coverage),
    ),
    (
        "tarpaulin.toml",
        "cargo-tarpaulin",
        Finding::Tool(ToolCategory::Coverage),
    ),
    ("ruff.toml", "Ruff", Finding::Tool(ToolCategory::Linter)),
    (".ruff.toml", "Ruff", Finding::Tool(ToolCategory::Linter)),
    (".flake8", "Flake8", Finding::Tool(ToolCategory::Linter)),
    (".pylintrc", "Pylint", Finding::Tool(ToolCategory::Linter)),
    ("mypy.ini", "mypy", Finding::Tool(ToolCategory::TypeChecker)),
    (
        ".golangci.*",
        "golangci-lint",
        Finding::Tool(ToolCategory::Linter),
    ),
    ("clippy.toml", "Clippy", Finding::Tool(ToolCategory::Linter)),
    (
        ".clippy.toml",
        "Clippy",
        Finding::Tool(ToolCategory::Linter),
    ),
    (
        "deny.toml",
        "cargo-deny",
        Finding::Tool(ToolCategory::Linter),
    ),
    (
        "rustfmt.toml",
        "rustfmt",
        Finding::Tool(ToolCategory::Formatter),
    ),
    (
        ".rustfmt.toml",
        "rustfmt",
        Finding::Tool(ToolCategory::Formatter),
    ),
    (
        "nextest.toml",
        "cargo-nextest",
        Finding::Tool(ToolCategory::TestRunner),
    ),
    (
        ".rubocop.yml",
        "RuboCop",
        Finding::Tool(ToolCategory::Linter),
    ),
    (
        "phpstan.neon*",
        "PHPStan",
        Finding::Tool(ToolCategory::Linter),
    ),
    ("psalm.xml*", "Psalm", Finding::Tool(ToolCategory::Linter)),
    (
        ".php-cs-fixer*",
        "PHP CS Fixer",
        Finding::Tool(ToolCategory::Formatter),
    ),
    (
        "infection.json*",
        "Infection",
        Finding::Tool(ToolCategory::Mutation),
    ),
    (
        "stryker.conf.*",
        "Stryker",
        Finding::Tool(ToolCategory::Mutation),
    ),
    (
        "stryker-config.json",
        "Stryker",
        Finding::Tool(ToolCategory::Mutation),
    ),
    (
        ".pre-commit-config.yaml",
        "pre-commit",
        Finding::Tool(ToolCategory::PreCommit),
    ),
    (
        "lefthook.yml",
        "Lefthook",
        Finding::Tool(ToolCategory::PreCommit),
    ),
    (
        "checkstyle.xml",
        "Checkstyle",
        Finding::Tool(ToolCategory::Linter),
    ),
    ("detekt.yml", "detekt", Finding::Tool(ToolCategory::Linter)),
    (
        ".swiftlint.yml",
        "SwiftLint",
        Finding::Tool(ToolCategory::Linter),
    ),
    (
        ".editorconfig",
        "EditorConfig",
        Finding::Tool(ToolCategory::Formatter),
    ),
    (
        "sonar-project.properties",
        "SonarQube",
        Finding::Tool(ToolCategory::Linter),
    ),
];

impl ManifestPatterns {
    pub fn compile() -> Result<Self, regex::Error> {
        use Finding::{Framework as F, Tool as T};
        use ManifestKind::*;
        use ToolCategory::*;
        const PYM: &[ManifestKind] = &[Python];
        const JVMM: &[ManifestKind] = &[Jvm];
        const NETM: &[ManifestKind] = &[DotNet];
        const RBM: &[ManifestKind] = &[Gemfile];
        const PHPM: &[ManifestKind] = &[Composer];
        let table: &[(&[ManifestKind], &str, &str, Finding)] = &[
            (PYM, r"(?i)\bpytest\b", "pytest", F(PY)),
            (PYM, r"(?i)\bhypothesis\b", "Hypothesis", F(PY)),
            (PYM, r"(?i)\bbehave\b", "behave", F(PY)),
            (PYM, r"(?i)\brobotframework\b", "Robot Framework", F(PY)),
            (PYM, r"(?i)\bplaywright\b", "Playwright", F(PY)),
            (PYM, r"(?i)\bselenium\b", "Selenium", F(PY)),
            (PYM, r"(?i)\bpytest-cov\b", "pytest-cov", T(Coverage)),
            (
                PYM,
                r"(?i)^\s*coverage\b|\[tool\.coverage|\bcoverage\[",
                "coverage.py",
                T(Coverage),
            ),
            (PYM, r"(?i)\bruff\b", "Ruff", T(Linter)),
            (PYM, r"(?i)\bflake8\b", "Flake8", T(Linter)),
            (PYM, r"(?i)\bpylint\b", "Pylint", T(Linter)),
            (PYM, r"(?i)\bblack\b", "Black", T(Formatter)),
            (PYM, r"(?i)\bisort\b", "isort", T(Formatter)),
            (PYM, r"(?i)\bmypy\b", "mypy", T(TypeChecker)),
            (PYM, r"(?i)\bpyright\b", "Pyright", T(TypeChecker)),
            (PYM, r"(?i)\bmutmut\b", "mutmut", T(Mutation)),
            (PYM, r"(?i)\btox\b", "tox", T(TestRunner)),
            (PYM, r"(?i)\bnox\b", "nox", T(TestRunner)),
            (&[Cargo], r"(?m)^\s*proptest\b", "proptest", F(RS)),
            (&[Cargo], r"(?m)^\s*quickcheck\b", "quickcheck", F(RS)),
            (&[Cargo], r"(?m)^\s*rstest\b", "rstest", F(RS)),
            (&[Cargo], r"(?m)^\s*insta\b", "insta", F(RS)),
            (&[Cargo], r"(?m)^\s*mockall\b", "mockall", F(RS)),
            (&[Cargo], r"(?m)^\s*criterion\b", "Criterion", F(RS)),
            (
                &[Cargo],
                r"(?m)^\s*\[(?:workspace\.)?lints\.clippy\]",
                "Clippy",
                T(Linter),
            ),
            (&[GoMod], r"github\.com/stretchr/testify", "testify", F(GO)),
            (&[GoMod], r"github\.com/onsi/ginkgo", "Ginkgo", F(GO)),
            (&[GoMod], r"github\.com/onsi/gomega", "Gomega", F(GO)),
            (
                &[GoMod],
                r"go\.uber\.org/mock|github\.com/golang/mock",
                "gomock",
                F(GO),
            ),
            (&[GoMod], r"github\.com/google/go-cmp", "go-cmp", F(GO)),
            (
                JVMM,
                r"junit-jupiter|org\.junit\.jupiter",
                "JUnit 5",
                F(JVM),
            ),
            (
                JVMM,
                r"<artifactId>junit</artifactId>|['\x22]junit:junit:",
                "JUnit 4",
                F(JVM),
            ),
            (JVMM, r"\btestng\b", "TestNG", F(JVM)),
            (JVMM, r"\bmockito\b", "Mockito", F(JVM)),
            (JVMM, r"\bassertj\b", "AssertJ", F(JVM)),
            (JVMM, r"\bhamcrest\b", "Hamcrest", F(JVM)),
            (JVMM, r"\brest-assured\b", "REST Assured", F(JVM)),
            (JVMM, r"\bselenium\b", "Selenium", F(JVM)),
            (JVMM, r"\bcucumber\b", "Cucumber", F(JVM)),
            (
                JVMM,
                r"spring-boot-starter-test",
                "Spring Boot Test",
                F(JVM),
            ),
            (JVMM, r"\btestcontainers\b", "Testcontainers", F(JVM)),
            (JVMM, r"\bkotest\b", "Kotest", F(JVM)),
            (JVMM, r"\bspock\b", "Spock", F(JVM)),
            (JVMM, r"\bjacoco\b", "JaCoCo", T(Coverage)),
            (JVMM, r"\bkover\b", "Kover", T(Coverage)),
            (JVMM, r"\bcheckstyle\b", "Checkstyle", T(Linter)),
            (JVMM, r"\bspotbugs\b", "SpotBugs", T(Linter)),
            (JVMM, r"\bpmd\b", "PMD", T(Linter)),
            (JVMM, r"\bktlint\b", "ktlint", T(Linter)),
            (JVMM, r"\bdetekt\b", "detekt", T(Linter)),
            (JVMM, r"\bspotless\b", "Spotless", T(Formatter)),
            (JVMM, r"\bpitest\b", "PIT", T(Mutation)),
            (NETM, r#"(?i)Include="xunit\b"#, "xUnit", F(NET)),
            (NETM, r#"(?i)Include="NUnit\b"#, "NUnit", F(NET)),
            (NETM, r#"(?i)Include="MSTest\."#, "MSTest", F(NET)),
            (NETM, r#"(?i)Include="Moq\b"#, "Moq", F(NET)),
            (NETM, r#"(?i)Include="NSubstitute\b"#, "NSubstitute", F(NET)),
            (
                NETM,
                r#"(?i)Include="FluentAssertions\b"#,
                "FluentAssertions",
                F(NET),
            ),
            (NETM, r#"(?i)Include="Shouldly\b"#, "Shouldly", F(NET)),
            (
                NETM,
                r#"(?i)Include="Microsoft\.Playwright"#,
                "Playwright",
                F(NET),
            ),
            (NETM, r#"(?i)Include="Selenium\."#, "Selenium", F(NET)),
            (
                NETM,
                r#"(?i)Include="(?:SpecFlow|Reqnroll)"#,
                "SpecFlow",
                F(NET),
            ),
            (
                NETM,
                r#"(?i)Include="Testcontainers"#,
                "Testcontainers",
                F(NET),
            ),
            (NETM, r#"(?i)Include="coverlet\."#, "coverlet", T(Coverage)),
            (
                NETM,
                r#"(?i)Include="StyleCop\.Analyzers"#,
                "StyleCop",
                T(Linter),
            ),
            (
                NETM,
                r#"(?i)Include="SonarAnalyzer"#,
                "SonarAnalyzer",
                T(Linter),
            ),
            (RBM, r#"['"]rspec(?:-rails)?['"]"#, "RSpec", F(RB)),
            (RBM, r#"['"]minitest['"]"#, "Minitest", F(RB)),
            (RBM, r#"['"]capybara['"]"#, "Capybara", F(RB)),
            (RBM, r#"['"]cucumber(?:-rails)?['"]"#, "Cucumber", F(RB)),
            (RBM, r#"['"]webmock['"]"#, "WebMock", F(RB)),
            (RBM, r#"['"]vcr['"]"#, "VCR", F(RB)),
            (RBM, r#"['"]simplecov['"]"#, "SimpleCov", T(Coverage)),
            (RBM, r#"['"]rubocop['"]"#, "RuboCop", T(Linter)),
            (RBM, r#"['"]mutant['"]"#, "Mutant", T(Mutation)),
            (PHPM, r#""phpunit/phpunit""#, "PHPUnit", F(PHP)),
            (PHPM, r#""pestphp/pest""#, "Pest", F(PHP)),
            (PHPM, r#""behat/behat""#, "Behat", F(PHP)),
            (PHPM, r#""codeception/codeception""#, "Codeception", F(PHP)),
            (PHPM, r#""mockery/mockery""#, "Mockery", F(PHP)),
            (PHPM, r#""phpstan/phpstan""#, "PHPStan", T(Linter)),
            (PHPM, r#""vimeo/psalm""#, "Psalm", T(Linter)),
            (
                PHPM,
                r#""squizlabs/php_codesniffer""#,
                "PHP_CodeSniffer",
                T(Linter),
            ),
            (
                PHPM,
                r#""friendsofphp/php-cs-fixer""#,
                "PHP CS Fixer",
                T(Formatter),
            ),
            (PHPM, r#""infection/infection""#, "Infection", T(Mutation)),
        ];
        let mut rules = Vec::with_capacity(table.len());
        for &(kinds, pattern, name, finding) in table {
            rules.push(Rule {
                kinds,
                re: Regex::new(pattern)?,
                name,
                finding,
            });
        }
        Ok(Self {
            rules,
            test_command: Regex::new(concat!(
                r"\b(?:npm|pnpm|yarn|bun)\s+(?:run\s+|-r\s+|--filter\s+\S+\s+|-w\s+)*(?:test|e2e|cypress|playwright|coverage)[\w:-]*",
                r"|\bnpx\s+(?:jest|vitest|playwright|cypress|mocha|ava)\b",
                r"|\b(?:jest|vitest|mocha|ava|karma)\b(?:\s|$)",
                r"|\bplaywright\s+test\b|\bcypress\s+run\b|\bnode\s+--test\b",
                r"|\bpytest\b|\bpython3?\s+-m\s+(?:pytest|unittest)\b|\btox\b|\bnox\b",
                r"|\bgo\s+test\b|\bcargo\s+(?:test|nextest|tarpaulin|llvm-cov)\b",
                r"|\bmvnw?\b.*\b(?:test|verify)\b|\bgradlew?\b.*\b(?:test|check)\b",
                r"|\bdotnet\s+test\b|\brspec\b|\brake\s+(?:test|spec)\b|\bphpunit\b|\bpest\b",
                r"|\bmake\s+test\b|\bturbo\s+(?:run\s+)?test\b|\bdeno\s+test\b|\bbun\s+test\b",
                r"|\bswift\s+test\b|\bflutter\s+test\b|\bmix\s+test\b|\bctest\b",
            ))?,
        })
    }
}

fn manifest_kind(name: &str) -> Option<ManifestKind> {
    let lower = name.to_ascii_lowercase();
    let kind = match lower.as_str() {
        "package.json" => ManifestKind::PackageJson,
        "pyproject.toml" | "setup.cfg" | "setup.py" | "pipfile" | "tox.ini" | "pytest.ini" => {
            ManifestKind::Python
        }
        "cargo.toml" => ManifestKind::Cargo,
        "go.mod" => ManifestKind::GoMod,
        "pom.xml" | "build.gradle" | "build.gradle.kts" | "build.sbt" => ManifestKind::Jvm,
        "directory.packages.props" | "packages.config" => ManifestKind::DotNet,
        "gemfile" => ManifestKind::Gemfile,
        "composer.json" => ManifestKind::Composer,
        "makefile" | "justfile" | "taskfile.yml" => ManifestKind::Make,
        _ if lower.starts_with("requirements") && lower.ends_with(".txt") => ManifestKind::Python,
        _ if lower.ends_with(".csproj") || lower.ends_with(".fsproj") => ManifestKind::DotNet,
        _ => return None,
    };
    Some(kind)
}

/// Whether a file is a manifest whose text should be kept for this module.
pub fn is_manifest(rel: &str) -> bool {
    manifest_kind(file_name(rel)).is_some()
}

fn file_name(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

fn glob_match(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => name == pattern,
    }
}

/// Accumulates findings; turns into sorted, deduplicated report sections.
#[derive(Default)]
pub struct Collector {
    frameworks: BTreeMap<String, (String, BTreeSet<String>)>,
    tools: BTreeMap<String, (ToolCategory, BTreeSet<String>)>,
    commands: BTreeSet<TestCommand>,
}

impl Collector {
    fn add(&mut self, name: &str, finding: Finding, evidence: String) {
        match finding {
            Finding::Framework(ecosystem) => {
                self.add_framework(name, ecosystem, evidence);
            }
            Finding::Tool(category) => {
                self.tools
                    .entry(name.to_string())
                    .or_insert_with(|| (category, BTreeSet::new()))
                    .1
                    .insert(evidence);
            }
        }
    }

    pub fn add_framework(&mut self, name: &str, ecosystem: &str, evidence: String) {
        self.frameworks
            .entry(name.to_string())
            .or_insert_with(|| (ecosystem.to_string(), BTreeSet::new()))
            .1
            .insert(evidence);
    }

    pub fn add_command(&mut self, command: TestCommand) {
        self.commands.insert(command);
    }

    pub fn add_tool(&mut self, name: &str, category: ToolCategory, evidence: String) {
        self.add(name, Finding::Tool(category), evidence);
    }

    /// Looks at a config file's name.
    pub fn config_file(&mut self, rel: &str) {
        let name = file_name(rel);
        for &(pattern, tool, finding) in CONFIG_FILES {
            if glob_match(pattern, name) {
                self.add(tool, finding, rel.to_string());
            }
        }
        if rel.starts_with(".husky/") || rel.contains("/.husky/") {
            self.add(
                "Husky",
                Finding::Tool(ToolCategory::PreCommit),
                ".husky/".into(),
            );
        }
    }

    /// Reads a manifest's text.
    pub fn manifest(&mut self, rel: &str, text: &str, p: &ManifestPatterns) {
        let Some(kind) = manifest_kind(file_name(rel)) else {
            return;
        };
        match kind {
            ManifestKind::PackageJson => self.package_json(rel, text, p),
            ManifestKind::Make => {
                for (i, line) in text.lines().enumerate() {
                    let cmd = line.trim();
                    if !cmd.starts_with('#') && p.test_command.is_match(cmd) {
                        self.add_command(TestCommand {
                            command: cmd.trim_start_matches('@').to_string(),
                            source: format!("{rel}:{}", i + 1),
                        });
                    }
                }
            }
            _ => {
                for rule in p.rules.iter().filter(|r| r.kinds.contains(&kind)) {
                    let found = text
                        .lines()
                        .enumerate()
                        .find(|(_, l)| rule.re.is_match(l))
                        .map(|(i, _)| i + 1);
                    if let Some(line) = found {
                        self.add(rule.name, rule.finding, format!("{rel}:{line}"));
                    }
                }
            }
        }
    }

    fn package_json(&mut self, rel: &str, text: &str, p: &ManifestPatterns) {
        let Ok(json) = serde_json::from_str::<Value>(text) else {
            return;
        };
        for section in [
            "dependencies",
            "devDependencies",
            "peerDependencies",
            "optionalDependencies",
        ] {
            let Some(deps) = json.get(section).and_then(Value::as_object) else {
                continue;
            };
            for dep in deps.keys() {
                for &(pattern, name, finding) in NPM_DEPS {
                    let hit = match pattern.strip_suffix('/') {
                        Some(scope) => dep.starts_with(scope) && dep.len() > scope.len(),
                        None => dep == pattern,
                    };
                    if hit {
                        self.add(name, finding, format!("{rel} ({section})"));
                    }
                }
            }
        }
        let Some(scripts) = json.get("scripts").and_then(Value::as_object) else {
            return;
        };
        for (key, value) in scripts {
            let Some(cmd) = value.as_str() else {
                continue;
            };
            let key_says_test = key
                .split([':', '-', '.'])
                .any(|part| matches!(part, "test" | "tests" | "e2e" | "spec" | "coverage" | "cy"))
                || key.starts_with("test");
            if key_says_test || p.test_command.is_match(cmd) {
                self.add_command(TestCommand {
                    command: cmd.to_string(),
                    source: format!("{rel}#scripts.{key}"),
                });
            }
            if cmd.contains("node --test") {
                self.add_framework("node:test", JS, format!("{rel}#scripts.{key}"));
            }
            let words: Vec<&str> = cmd.split_whitespace().collect();
            let runners: [(&[&str], &str); 5] = [
                (&["vitest"], "Vitest"),
                (&["jest"], "Jest"),
                (&["mocha"], "Mocha"),
                (&["playwright", "test"], "Playwright"),
                (&["cypress", "run"], "Cypress"),
            ];
            for (needle, name) in runners {
                if words.windows(needle.len()).any(|w| w == needle) {
                    self.add_framework(name, JS, format!("{rel}#scripts.{key}"));
                }
            }
        }
    }

    pub fn finish(self) -> (Vec<Framework>, Vec<Tool>, Vec<TestCommand>) {
        let frameworks = self
            .frameworks
            .into_iter()
            .map(|(name, (ecosystem, evidence))| Framework {
                name,
                ecosystem,
                evidence: evidence.into_iter().collect(),
            })
            .collect();
        let mut tools: Vec<Tool> = self
            .tools
            .into_iter()
            .map(|(name, (category, evidence))| Tool {
                name,
                category,
                evidence: evidence.into_iter().collect(),
            })
            .collect();
        tools.sort_by(|a, b| (a.category, &a.name).cmp(&(b.category, &b.name)));
        (frameworks, tools, self.commands.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_json_deps_and_scripts() {
        let p = ManifestPatterns::compile().unwrap();
        let mut c = Collector::default();
        let text = r#"{
          "scripts": { "test": "vitest run", "lint": "eslint .", "e2e": "playwright test", "build": "tsc" },
          "devDependencies": { "vitest": "^3", "@testing-library/react": "^16", "eslint": "^9", "@vitest/coverage-v8": "^3" }
        }"#;
        c.manifest("web/package.json", text, &p);
        let (fw, tools, cmds) = c.finish();
        let names: Vec<_> = fw.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Playwright", "Testing Library", "Vitest"]);
        assert!(
            tools
                .iter()
                .any(|t| t.name == "ESLint" && t.category == ToolCategory::Linter)
        );
        assert!(tools.iter().any(|t| t.category == ToolCategory::Coverage));
        let cmds: Vec<_> = cmds.iter().map(|c| c.command.as_str()).collect();
        assert_eq!(cmds, ["playwright test", "vitest run"]);
    }

    #[test]
    fn text_manifests() {
        let p = ManifestPatterns::compile().unwrap();
        let mut c = Collector::default();
        c.manifest("pyproject.toml", "[project.optional-dependencies]\ntest = [\"pytest>=8\", \"pytest-cov\"]\n[tool.ruff]\n", &p);
        c.manifest(
            "pom.xml",
            "<artifactId>junit-jupiter</artifactId>\n<artifactId>jacoco-maven-plugin</artifactId>",
            &p,
        );
        c.manifest("App.Tests/App.Tests.csproj", "<PackageReference Include=\"xunit\" Version=\"2\" />\n<PackageReference Include=\"coverlet.collector\" />", &p);
        c.manifest("Makefile", "test:\n\tgo test ./...\n", &p);
        let (fw, tools, cmds) = c.finish();
        let names: Vec<_> = fw.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["JUnit 5", "pytest", "xUnit"]);
        let tools: Vec<_> = tools.iter().map(|t| t.name.as_str()).collect();
        assert!(
            tools.contains(&"JaCoCo") && tools.contains(&"coverlet") && tools.contains(&"Ruff")
        );
        assert_eq!(cmds[0].command, "go test ./...");
        assert_eq!(cmds[0].source, "Makefile:2");
    }
}
