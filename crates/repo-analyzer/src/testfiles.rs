//! Test-file classification, test-case counting and level hints.

use regex::Regex;

use crate::lang::Language;
use crate::model::{LevelBasis, TestLevel};
use crate::scan::{self, Lines, Syntax};

/// How a path relates to tests, before looking at its content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathKind {
    /// The file name says test: `cart.test.js`, `test_cart.py`, `CartTest.java`.
    TestByName,
    /// The file sits in a test directory: `__tests__/`, `tests/`, `src/test/`.
    /// It counts as a test file only if it holds test cases; otherwise it is
    /// a helper or fixture.
    TestByDirectory,
    /// Anything else.
    Other,
}

/// One test case found in a file.
#[derive(Debug, Clone)]
pub struct CaseSite {
    /// 1-based line of the declaration.
    pub line: usize,
    /// Byte offset where the declaration starts, attributes included.
    pub header_start: usize,
    /// Byte range of the body, without the test's name, when it was found.
    pub body: Option<(usize, usize)>,
    /// Declared as skipped or todo (`xit`, `.skip`, `.todo`).
    pub skipped: bool,
}

pub struct TestPatterns {
    js_case: Regex,
    py_case: Regex,
    go_case: Regex,
    rust_case: Regex,
    jvm_case: Regex,
    spock_case: Regex,
    dotnet_attr: Regex,
    ruby_case: Regex,
    php_case: Regex,
    swift_case: Regex,
    elixir_case: Regex,
    rust_cfg_test: Regex,
    rust_mod: Regex,
    e2e_content: Regex,
    integration_content: Regex,
    assertion: Regex,
    header_assertion: Regex,
    go_helper_call: Regex,
    js_relative_import: Regex,
    py_import: Regex,
    jvm_import: Regex,
    rust_use: Regex,
    ruby_require: Regex,
    php_use: Regex,
}

impl TestPatterns {
    pub fn compile() -> Result<Self, regex::Error> {
        Ok(Self {
            js_case: Regex::new(
                r"(?m)^[ \t]*(?:it|test|specify|xit|fit|xtest)((?:\.(?:only|skip|todo|concurrent|failing|each|fixme|sequential|serial))*)[ \t]*[(`]",
            )?,
            py_case: Regex::new(r"(?m)^[ \t]*(?:async[ \t]+)?def[ \t]+test\w*[ \t]*\(")?,
            go_case: Regex::new(r"(?m)^func[ \t]+((?:Test|Fuzz)\w*)[ \t]*\(")?,
            rust_case: Regex::new(
                r"(?m)^[ \t]*#\[(?:(?:\w+::)*test(?:\([^\]]*\))?|rstest|quickcheck)\]",
            )?,
            jvm_case: Regex::new(
                r"(?m)(?:^|\s)@(?:Test|ParameterizedTest|RepeatedTest|TestFactory|TestTemplate|Property)\b",
            )?,
            spock_case: Regex::new(r#"(?m)^[ \t]*def[ \t]+["'][^"'\n]+["'][ \t]*\("#)?,
            dotnet_attr: Regex::new(
                r"\[<?[ \t]*(?:[\w.]+\.)?(?:Fact|Theory|Test|TestCase|TestCaseSource|TestMethod|DataTestMethod|SkippableFact|SkippableTheory)\b",
            )?,
            ruby_case: Regex::new(
                r#"(?m)^[ \t]*(?:(?:it|specify|scenario|example|its)\b[ \t]*(?:\(|['"]|do\b|\{)|def[ \t]+test_\w*|test[ \t]+['"])"#,
            )?,
            php_case: Regex::new(
                r#"(?m)^[ \t]*(?:(?:public[ \t]+)?function[ \t]+test\w*[ \t]*\(|(?:/\*\*|\*)[ \t]*@test\b|#\[Test\]|(?:it|test)[ \t]*\([ \t]*['"])"#,
            )?,
            swift_case: Regex::new(r"(?m)^[ \t]*func[ \t]+test\w*[ \t]*\(|^[ \t]*@Test\b")?,
            elixir_case: Regex::new(r#"(?m)^[ \t]*test[ \t]+""#)?,
            rust_cfg_test: Regex::new(r"(?m)^[ \t]*#\[cfg\(test\)\][ \t]*\r?$")?,
            rust_mod: Regex::new(r"^[ \t]*(?:pub(?:\([\w ]+\))?[ \t]+)?mod[ \t]+\w+")?,
            e2e_content: Regex::new(
                r#"@playwright/test|\bcy\.visit\(|\bpuppeteer\b|\bselenium\b|\bwebdriver(?:io)?\b|\bWebDriver\b|\bpage\.goto\(|\bCapybara\b|type:\s*:(?:feature|system)\b|\bMicrosoft\.Playwright\b"#,
            )?,
            integration_content: Regex::new(
                r#"\bsupertest\b|\btestcontainers\b|(?i:testcontainers)|@SpringBootTest\b|\bWebApplicationFactory\b|\bTestServer\b|#\[sqlx::test\b|\bTestClient\(|@pytest\.mark\.integration\b|\bhttptest\.NewServer\("#,
            )?,
            assertion: Regex::new(
                r"(?i:\b(?:assert|expect|verify|should|ensure|must)\w*\s*[!(.{<\[])|\bassert\b|\bshould\b|\bis_expected\b|\brequire\.\w+\(|\bt\.(?:Error|Errorf|Fatal|Fatalf|Fail|FailNow)\b|\bpanic!|\bfail\w*\s*\(|\bthrow\b|\bcy\.|\braises\(|\.unwrap\(\)|\?;",
            )?,
            header_assertion: Regex::new(
                r"\(\s*expected\s*=|\bExpectedException\b|#\[should_panic\b|\bassertThrows\b",
            )?,
            go_helper_call: Regex::new(r"[(,][ \t]*t[ \t]*[,)]")?,
            js_relative_import: Regex::new(
                r#"(?:\bfrom|\bimport|\brequire\(|\bimport\()\s*['"](\.{1,2}/[^'"]+)['"]"#,
            )?,
            py_import: Regex::new(
                r"(?m)^[ \t]*(?:from[ \t]+([\w.]+)[ \t]+import|import[ \t]+([\w.]+))",
            )?,
            jvm_import: Regex::new(r"(?m)^[ \t]*import[ \t]+(?:static[ \t]+)?([\w.]+)")?,
            rust_use: Regex::new(r"(?m)^[ \t]*(?:pub[ \t]+)?use[ \t]+([\w:]+)")?,
            ruby_require: Regex::new(r#"(?m)^[ \t]*require(?:_relative)?[ \t(]+['"]([^'"]+)['"]"#)?,
            php_use: Regex::new(r"(?m)^[ \t]*use[ \t]+([\w\\]+)")?,
        })
    }
}

/// Classifies a path by ecosystem conventions.
pub fn classify_path(rel: &str, lang: Language) -> PathKind {
    let lower = rel.to_ascii_lowercase();
    let (dir, name) = rel.rsplit_once('/').unwrap_or(("", rel));
    let lname = name.to_ascii_lowercase();
    let stem = name.split('.').next().unwrap_or(name);
    let dirs: Vec<&str> = if dir.is_empty() {
        Vec::new()
    } else {
        dir.split('/').collect()
    };
    let in_dir = |names: &[&str]| {
        dirs.iter()
            .any(|d| names.iter().any(|n| d.eq_ignore_ascii_case(n)))
    };

    let by_name = match lang {
        Language::JavaScript | Language::TypeScript => {
            lname.contains(".test.")
                || lname.contains(".spec.")
                || lname.contains(".cy.")
                || lname.contains(".e2e.")
        }
        Language::Python => {
            (lname.starts_with("test_") || lname.ends_with("_test.py")) && lname.ends_with(".py")
        }
        Language::Go => lname.ends_with("_test.go"),
        Language::Java | Language::Kotlin | Language::Groovy | Language::Scala => {
            stem.ends_with("Test")
                || stem.ends_with("Tests")
                || stem.ends_with("IT")
                || stem.ends_with("Spec")
                || stem.ends_with("Suite")
        }
        Language::CSharp | Language::FSharp => {
            stem.ends_with("Tests") || stem.ends_with("Test") || stem.ends_with("Spec")
        }
        Language::Ruby => lname.ends_with("_spec.rb") || lname.ends_with("_test.rb"),
        Language::Php => stem.ends_with("Test"),
        Language::Swift => stem.ends_with("Tests") || stem.ends_with("Test"),
        Language::Dart => lname.ends_with("_test.dart"),
        Language::Elixir => lname.ends_with("_test.exs"),
        _ => false,
    };
    if by_name {
        return PathKind::TestByName;
    }

    let by_dir = match lang {
        Language::JavaScript | Language::TypeScript => in_dir(&[
            "__tests__",
            "cypress",
            "e2e",
            "playwright",
            "test",
            "tests",
            "spec",
        ]),
        Language::Python => in_dir(&["tests", "test"]),
        Language::Rust => in_dir(&["tests"]),
        Language::Java | Language::Kotlin | Language::Groovy | Language::Scala => {
            lower.contains("src/test/")
                || lower.contains("src/androidtest/")
                || lower.contains("src/integrationtest/")
                || lower.contains("src/it/")
        }
        Language::CSharp | Language::FSharp => dirs.iter().any(|d| {
            let d = d.to_ascii_lowercase();
            d.ends_with(".tests") || d.ends_with(".test") || d.ends_with("tests")
        }),
        Language::Ruby => in_dir(&["spec", "test"]),
        Language::Php => in_dir(&["tests", "test"]),
        Language::Swift => dirs.iter().any(|d| d.ends_with("Tests")),
        _ => false,
    };
    if by_dir {
        PathKind::TestByDirectory
    } else {
        PathKind::Other
    }
}

/// Finds the test cases declared in a file.
pub fn find_cases(text: &str, lang: Language, p: &TestPatterns) -> Vec<CaseSite> {
    let lines = Lines::new(text);
    let syntax = Syntax::for_language(lang);
    let site = |start: usize, body: Option<(usize, usize)>, skipped: bool| CaseSite {
        line: lines.line_of(start),
        header_start: start,
        body,
        skipped,
    };
    match lang {
        Language::JavaScript | Language::TypeScript | Language::Scala | Language::Dart => p
            .js_case
            .captures_iter(text)
            .filter_map(|c| {
                let m = c.get(0)?;
                let modifiers = c.get(1).map_or("", |g| g.as_str());
                let skipped = modifiers.contains("skip")
                    || modifiers.contains("todo")
                    || m.as_str().trim_start().starts_with('x');
                // `.each` tables call the body in a second set of parentheses.
                let body = if modifiers.contains("each") || !m.as_str().ends_with('(') {
                    None
                } else {
                    js_body(text, m.end() - 1, syntax)
                };
                Some(site(m.start(), body, skipped))
            })
            .collect(),
        Language::Python => p
            .py_case
            .find_iter(text)
            .map(|m| site(m.start(), Some(indented_block(text, m.start())), false))
            .collect(),
        Language::Go => p
            .go_case
            .captures_iter(text)
            .filter_map(|c| {
                let m = c.get(0)?;
                let name = c.get(1)?.as_str();
                let rest = name.trim_start_matches("Test").trim_start_matches("Fuzz");
                if name == "TestMain" || rest.starts_with(|ch: char| ch.is_ascii_lowercase()) {
                    return None;
                }
                Some(site(m.start(), brace_body(text, m.start(), syntax), false))
            })
            .collect(),
        Language::Rust => p
            .rust_case
            .find_iter(text)
            .map(|m| site(m.start(), brace_body(text, m.start(), syntax), false))
            .collect(),
        Language::Java | Language::Kotlin | Language::Groovy => {
            let mut sites: Vec<CaseSite> = p
                .jvm_case
                .find_iter(text)
                .map(|m| {
                    let start = m.start() + m.as_str().find('@').unwrap_or(0);
                    site(start, brace_body(text, start, syntax), false)
                })
                .collect();
            if lang == Language::Groovy {
                sites.extend(
                    p.spock_case
                        .find_iter(text)
                        .map(|m| site(m.start(), brace_body(text, m.start(), syntax), false)),
                );
                sites.sort_by_key(|s| s.line);
            }
            sites
        }
        Language::CSharp | Language::FSharp => dotnet_cases(text, &lines, syntax, p),
        Language::Ruby => p
            .ruby_case
            .find_iter(text)
            .map(|m| site(m.start(), Some(indented_block(text, m.start())), false))
            .collect(),
        Language::Php => p
            .php_case
            .find_iter(text)
            .map(|m| site(m.start(), brace_body(text, m.start(), syntax), false))
            .collect(),
        Language::Swift => p
            .swift_case
            .find_iter(text)
            .map(|m| site(m.start(), brace_body(text, m.start(), syntax), false))
            .collect(),
        Language::Elixir => p
            .elixir_case
            .find_iter(text)
            .map(|m| site(m.start(), Some(indented_block(text, m.start())), false))
            .collect(),
        _ => Vec::new(),
    }
}

/// .NET attributes come in groups on consecutive lines (`[Theory]` then
/// several `[InlineData]`); a group with a test attribute is one case.
fn dotnet_cases(text: &str, lines: &Lines, syntax: Syntax, p: &TestPatterns) -> Vec<CaseSite> {
    let mut sites = Vec::new();
    let mut offset = 0;
    let mut in_group_with_test = false;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let is_attr = trimmed.starts_with('[');
        if is_attr {
            if !in_group_with_test && p.dotnet_attr.is_match(trimmed) {
                in_group_with_test = true;
                sites.push(CaseSite {
                    line: lines.line_of(offset),
                    header_start: offset,
                    body: brace_body(text, offset, syntax),
                    skipped: trimmed.contains("Skip"),
                });
            }
        } else if !trimmed.is_empty() {
            in_group_with_test = false;
        }
        offset += line.len();
    }
    sites
}

/// The first `{...}` block after `start`.
fn brace_body(text: &str, start: usize, syntax: Syntax) -> Option<(usize, usize)> {
    let open = start + text.get(start..)?.find('{')?;
    let close = scan::matching_close(text, open, syntax)?;
    Some((open, close + 1))
}

/// The callback of `it("name", () => ...)`: from its `=>` or `function` to the
/// call's closing parenthesis, so that the test's name is left out.
fn js_body(text: &str, open_paren: usize, syntax: Syntax) -> Option<(usize, usize)> {
    let close = scan::matching_close(text, open_paren, syntax)?;
    let call = &text[open_paren..close];
    let start = [call.find("=>"), call.find("function")]
        .into_iter()
        .flatten()
        .min()?;
    Some((open_paren + start, close + 1))
}

/// The block of the line holding `start`: every following line that is blank
/// or indented deeper. For one-line Ruby blocks (`it { ... }`, `it "x" do`)
/// the part of the first line after `{` or ` do` is included. Python, Ruby,
/// Elixir.
fn indented_block(text: &str, start: usize) -> (usize, usize) {
    let line_start = text[..start].rfind('\n').map_or(0, |i| i + 1);
    let mut lines = text[line_start..].split_inclusive('\n');
    let first = lines.next().unwrap_or("");
    let base = scan::indent(first);
    let body_start = line_start
        + first
            .rfind(" do")
            .or_else(|| first.find('{'))
            .unwrap_or(first.len());
    let mut end = line_start + first.len();
    for line in lines {
        let trimmed = line.trim();
        if !trimmed.is_empty() && scan::indent(line) <= base {
            // Ruby closes with `end` at the same indent; include it.
            if trimmed == "end" {
                end += line.len();
            }
            break;
        }
        end += line.len();
    }
    (body_start, end)
}

/// Counts Rust `#[cfg(test)]` modules.
pub fn rust_test_modules(text: &str, p: &TestPatterns) -> usize {
    let mut count = 0;
    for m in p.rust_cfg_test.find_iter(text) {
        let next = text[m.end()..]
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.starts_with("#[") && !l.starts_with("//"));
        if next.is_some_and(|l| p.rust_mod.is_match(l)) {
            count += 1;
        }
    }
    count
}

/// The test level of a test file, and what decided it.
pub fn level(rel: &str, lang: Language, text: &str, p: &TestPatterns) -> (TestLevel, LevelBasis) {
    let lower = rel.to_ascii_lowercase();
    let (dir, name) = lower.rsplit_once('/').unwrap_or(("", lower.as_str()));
    let dirs: Vec<&str> = dir.split('/').filter(|d| !d.is_empty()).collect();
    let dir_is = |pred: &dyn Fn(&str) -> bool| dirs.iter().any(|d| pred(d));

    let e2e_path = dir_is(&|d| {
        d.starts_with("e2e")
            || d.ends_with("e2e")
            || matches!(
                d,
                "cypress"
                    | "playwright"
                    | "end-to-end"
                    | "acceptance"
                    | "ui-tests"
                    | "uitests"
                    | "selenium"
                    | "features"
            )
    }) || name.contains(".e2e.")
        || name.contains(".cy.")
        || name.contains("_e2e")
        || name.contains("-e2e")
        || name.starts_with("e2e");
    if e2e_path {
        return (TestLevel::E2e, LevelBasis::Path);
    }

    let original_stem = rel
        .rsplit('/')
        .next()
        .and_then(|n| n.split('.').next())
        .unwrap_or("");
    let integration_path = dir_is(&|d| {
        d.contains("integration")
            || d.starts_with("integ")
            || matches!(d, "it" | "itest" | "api-tests" | "contract" | "contracts")
    }) || name.contains("integration")
        || name.contains(".int.")
        || (matches!(lang, Language::Java | Language::Kotlin | Language::Groovy)
            && original_stem.ends_with("IT"));
    if integration_path {
        return (TestLevel::Integration, LevelBasis::Path);
    }

    if p.e2e_content.is_match(text) {
        return (TestLevel::E2e, LevelBasis::Content);
    }
    if p.integration_content.is_match(text) {
        return (TestLevel::Integration, LevelBasis::Content);
    }
    if lang == Language::Rust && dirs.contains(&"tests") {
        // Cargo builds `tests/` as separate crates against the public API.
        return (TestLevel::Integration, LevelBasis::Convention);
    }
    (TestLevel::Unit, LevelBasis::Default)
}

/// The framework a test file uses, from its own imports and idioms.
pub fn framework(rel: &str, lang: Language, text: &str) -> Option<&'static str> {
    let has = |needle: &str| text.contains(needle);
    let name = match lang {
        Language::JavaScript | Language::TypeScript => {
            if has("@playwright/test") {
                "Playwright"
            } else if has("cy.visit(")
                || has("cy.get(")
                || rel.to_ascii_lowercase().contains("cypress/")
            {
                "Cypress"
            } else if has("\"vitest\"") || has("'vitest'") {
                "Vitest"
            } else if has("node:test") {
                "node:test"
            } else if has("@jest/globals") || has("jest.") {
                "Jest"
            } else if has("\"ava\"") || has("'ava'") {
                "AVA"
            } else if has("\"mocha\"") || has("'mocha'") || has("\"chai\"") || has("'chai'") {
                "Mocha"
            } else {
                return None;
            }
        }
        Language::Python => {
            if has("pytest") {
                "pytest"
            } else if has("unittest") {
                "unittest"
            } else {
                return None;
            }
        }
        Language::Go => {
            if has("github.com/onsi/ginkgo") {
                "Ginkgo"
            } else if has("github.com/stretchr/testify") {
                "testify"
            } else {
                "go test"
            }
        }
        Language::Rust => "cargo test",
        Language::Java | Language::Kotlin | Language::Groovy | Language::Scala => {
            if has("org.junit.jupiter") {
                "JUnit 5"
            } else if has("org.testng") {
                "TestNG"
            } else if has("org.junit") {
                "JUnit 4"
            } else if has("io.kotest") {
                "Kotest"
            } else if has("spock.lang") {
                "Spock"
            } else if has("org.scalatest") {
                "ScalaTest"
            } else {
                return None;
            }
        }
        Language::CSharp | Language::FSharp => {
            if has("Xunit") {
                "xUnit"
            } else if has("NUnit") {
                "NUnit"
            } else if has("Microsoft.VisualStudio.TestTools") {
                "MSTest"
            } else {
                return None;
            }
        }
        Language::Ruby => {
            if has("Minitest") || has("ActiveSupport::TestCase") {
                "Minitest"
            } else if rel.ends_with("_spec.rb") || has("RSpec") {
                "RSpec"
            } else {
                return None;
            }
        }
        Language::Php => {
            if has("PHPUnit") || has("extends TestCase") {
                "PHPUnit"
            } else if has("it(") || has("test(") {
                "Pest"
            } else {
                return None;
            }
        }
        Language::Swift => "XCTest",
        _ => return None,
    };
    Some(name)
}

/// Names a test file refers to, normalized like module keys: relative imports,
/// imported modules and classes. Used to map sources to tests.
pub fn referenced_modules(rel: &str, lang: Language, text: &str, p: &TestPatterns) -> Vec<String> {
    let mut out = Vec::new();
    let dir = rel.rsplit_once('/').map_or("", |(d, _)| d);
    match lang {
        Language::JavaScript | Language::TypeScript => {
            for c in p.js_relative_import.captures_iter(text) {
                if let Some(spec) = c.get(1) {
                    let resolved = join_relative(dir, spec.as_str());
                    out.extend(module_keys(&resolved));
                }
            }
        }
        Language::Python => {
            for c in p.py_import.captures_iter(text) {
                if let Some(module) = c.get(1).or_else(|| c.get(2))
                    && let Some(last) = module.as_str().rsplit('.').find(|s| !s.is_empty())
                {
                    out.push(normalize(last));
                }
            }
        }
        Language::Java | Language::Kotlin | Language::Groovy | Language::Scala => {
            for c in p.jvm_import.captures_iter(text) {
                if let Some(path) = c.get(1)
                    && let Some(last) = path.as_str().rsplit('.').find(|s| *s != "*")
                {
                    out.push(normalize(last));
                }
            }
        }
        Language::Rust => {
            for c in p.rust_use.captures_iter(text) {
                if let Some(path) = c.get(1) {
                    out.extend(
                        path.as_str()
                            .split("::")
                            .skip(1)
                            .filter(|s| !s.is_empty() && *s != "self" && *s != "super")
                            .map(normalize),
                    );
                }
            }
        }
        Language::Ruby => {
            for c in p.ruby_require.captures_iter(text) {
                if let Some(path) = c.get(1) {
                    out.extend(module_keys(path.as_str()));
                }
            }
        }
        Language::Php => {
            for c in p.php_use.captures_iter(text) {
                if let Some(path) = c.get(1)
                    && let Some(last) = path.as_str().rsplit('\\').next()
                {
                    out.push(normalize(last));
                }
            }
        }
        _ => {}
    }
    out.retain(|k| !k.is_empty());
    out
}

fn join_relative(dir: &str, spec: &str) -> String {
    let mut parts: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    for seg in spec.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

/// Lowercased, with `_`, `-` and `.` removed: `cart_service`, `cart-service`
/// and `CartService` all become `cartservice`.
pub fn normalize(name: &str) -> String {
    name.chars()
        .filter(|c| !matches!(c, '_' | '-' | '.'))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Keys a source module answers to: its stem, or its directory for
/// `index.ts`, `mod.rs`, `__init__.py`.
pub fn module_keys(rel: &str) -> Vec<String> {
    let mut parts = rel.rsplit('/');
    let name = parts.next().unwrap_or(rel);
    let parent = parts.next();
    let stem = name.split('.').next().unwrap_or(name);
    let mut keys = vec![normalize(stem)];
    if matches!(stem, "index" | "mod" | "__init__" | "lib" | "main")
        && let Some(parent) = parent
    {
        keys.push(normalize(parent));
    }
    keys
}

/// The module key a test file name points at: `cart.test.ts`, `test_cart.py`,
/// `cart_test.go`, `CartTest.java`, `CartIT.java` all give `cart`.
pub fn test_subject_key(rel: &str) -> String {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let mut stem = match name.rsplit_once('.') {
        Some((stem, _)) => stem,
        None => name,
    };
    const SUFFIXES: &[&str] = &[
        ".test",
        ".spec",
        ".cy",
        ".e2e",
        ".integration",
        ".int",
        ".unit",
        "_test",
        "_spec",
        "-test",
        "-spec",
        "_tests",
        "Tests",
        "Test",
        "IT",
        "Spec",
        "Suite",
    ];
    const PREFIXES: &[&str] = &["test_", "test-", "Test"];
    loop {
        let before = stem;
        for suffix in SUFFIXES {
            if let Some(s) = stem.strip_suffix(suffix)
                && !s.is_empty()
            {
                stem = s;
            }
        }
        for prefix in PREFIXES {
            if let Some(s) = stem.strip_prefix(prefix)
                && !s.is_empty()
                // `Testing.java` is not a test of `ing`.
                && (*prefix != "Test" || s.starts_with(|c: char| c.is_ascii_uppercase()))
            {
                stem = s;
            }
        }
        if stem == before {
            break;
        }
    }
    normalize(stem)
}

/// Whether a test case asserts anything: an expected-exception attribute in
/// its header, or an assertion-like call in its body once comments are gone.
/// `None` when the body could not be delimited.
pub fn case_asserts(text: &str, site: &CaseSite, lang: Language, p: &TestPatterns) -> Option<bool> {
    let (start, end) = site.body?;
    let header = text.get(site.header_start..start).unwrap_or("");
    if p.header_assertion.is_match(header) {
        return Some(true);
    }
    let body = text.get(start..end)?;
    if lang == Language::Go && p.go_helper_call.is_match(body) {
        // Passing `t` to a helper delegates the assertions.
        return Some(true);
    }
    Some(has_assertion(body, lang, p))
}

/// Whether a body contains something that looks like an assertion, after
/// removing comments.
pub fn has_assertion(body: &str, lang: Language, p: &TestPatterns) -> bool {
    let syntax = Syntax::for_language(lang);
    let cleaned = if syntax.slash_comments {
        scan::strip_slash_comments(body)
    } else {
        body.lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .collect::<Vec<_>>()
            .join("\n")
    };
    p.assertion.is_match(&cleaned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pats() -> TestPatterns {
        TestPatterns::compile().unwrap()
    }

    #[test]
    fn classifies_paths_per_ecosystem() {
        use Language::*;
        use PathKind::*;
        let cases = [
            ("src/cart.test.ts", TypeScript, TestByName),
            ("src/cart.spec.js", JavaScript, TestByName),
            ("src/__tests__/cart.js", JavaScript, TestByDirectory),
            ("cypress/e2e/login.cy.js", JavaScript, TestByName),
            ("tests/test_cart.py", Python, TestByName),
            ("pkg/cart_test.py", Python, TestByName),
            ("tests/helpers.py", Python, TestByDirectory),
            ("cart/cart_test.go", Go, TestByName),
            ("tests/api.rs", Rust, TestByDirectory),
            ("src/lib.rs", Rust, Other),
            ("src/test/java/a/CartTest.java", Java, TestByName),
            ("src/test/java/a/Fixtures.java", Java, TestByDirectory),
            ("Shop.Tests/CartTests.cs", CSharp, TestByName),
            ("Shop.Tests/Helpers.cs", CSharp, TestByDirectory),
            ("spec/cart_spec.rb", Ruby, TestByName),
            ("tests/CartTest.php", Php, TestByName),
            ("src/cart.ts", TypeScript, Other),
        ];
        for (path, lang, want) in cases {
            assert_eq!(classify_path(path, lang), want, "{path}");
        }
    }

    #[test]
    fn subject_keys_strip_test_markers() {
        assert_eq!(test_subject_key("test/cart.test.js"), "cart");
        assert_eq!(
            test_subject_key("tests/test_cart_service.py"),
            "cartservice"
        );
        assert_eq!(test_subject_key("x/cart_test.go"), "cart");
        assert_eq!(test_subject_key("a/CartServiceTest.java"), "cartservice");
        assert_eq!(test_subject_key("a/CartIT.java"), "cart");
        assert_eq!(test_subject_key("a/cart.integration.test.ts"), "cart");
        assert_eq!(test_subject_key("spec/cart_spec.rb"), "cart");
        assert_eq!(test_subject_key("a/Testing.java"), "testing");
    }

    #[test]
    fn counts_js_cases_but_not_describe_or_hooks() {
        let text = "describe('a', () => {\n  beforeEach(() => {});\n  it('x', () => {});\n  test.skip('y', () => {});\n  test.each([1])('z %i', () => {});\n  test.describe('n', () => {});\n});\n";
        let cases = find_cases(text, Language::JavaScript, &pats());
        assert_eq!(cases.len(), 3);
        assert!(cases[1].skipped);
    }

    #[test]
    fn counts_go_tests_but_not_test_main() {
        let text = "func TestMain(m *testing.M) {}\nfunc TestAdd(t *testing.T) {}\nfunc Testable() {}\nfunc FuzzX(f *testing.F) {}\n";
        assert_eq!(find_cases(text, Language::Go, &pats()).len(), 2);
    }

    #[test]
    fn counts_dotnet_attribute_groups_once() {
        let text = "[Theory]\n[InlineData(1)]\n[InlineData(2)]\npublic void A(int x) { Assert.True(x > 0); }\n\n[Fact]\npublic void B() { }\n";
        assert_eq!(find_cases(text, Language::CSharp, &pats()).len(), 2);
    }

    #[test]
    fn counts_rust_test_attributes_and_modules() {
        let text = "#[cfg(test)]\nmod tests {\n    #[test]\n    fn a() {}\n    #[tokio::test(flavor = \"multi_thread\")]\n    async fn b() {}\n}\n";
        let p = pats();
        assert_eq!(find_cases(text, Language::Rust, &p).len(), 2);
        assert_eq!(rust_test_modules(text, &p), 1);
    }

    #[test]
    fn test_names_are_not_assertions() {
        let p = pats();
        let text = "it('should add items', () => {\n  cart.add(1);\n});\n";
        let cases = find_cases(text, Language::JavaScript, &p);
        assert_eq!(
            case_asserts(text, &cases[0], Language::JavaScript, &p),
            Some(false)
        );

        let java = "@Test\nvoid shouldAddItems() {\n  cart.add(1);\n}\n@Test(expected = X.class)\nvoid throwsX() { cart.add(-1); }\n";
        let cases = find_cases(java, Language::Java, &p);
        assert_eq!(
            case_asserts(java, &cases[0], Language::Java, &p),
            Some(false)
        );
        assert_eq!(
            case_asserts(java, &cases[1], Language::Java, &p),
            Some(true)
        );

        let ruby = "it 'should add' do\n  cart.add(1)\nend\nit { is_expected.to be_empty }\n";
        let cases = find_cases(ruby, Language::Ruby, &p);
        assert_eq!(cases.len(), 2);
        assert_eq!(
            case_asserts(ruby, &cases[0], Language::Ruby, &p),
            Some(false)
        );
        assert_eq!(
            case_asserts(ruby, &cases[1], Language::Ruby, &p),
            Some(true)
        );
    }

    #[test]
    fn finds_assertions_outside_comments() {
        let p = pats();
        assert!(!has_assertion(
            "{ try { f() } catch { // expected\n } }",
            Language::JavaScript,
            &p
        ));
        assert!(has_assertion(
            "{ assert.equal(a, 1) }",
            Language::JavaScript,
            &p
        ));
        assert!(has_assertion(
            "def test_a():\n    assert a == 1\n",
            Language::Python,
            &p
        ));
        assert!(!has_assertion(
            "def test_a():\n    # assert a\n    f()\n",
            Language::Python,
            &p
        ));
        assert!(has_assertion(
            "{ if got != 1 { t.Errorf(\"x\") } }",
            Language::Go,
            &p
        ));
        assert!(has_assertion("{ assert_eq!(a, 1); }", Language::Rust, &p));
    }
}
