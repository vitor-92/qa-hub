//! Heuristic test smells, found line by line with per-language patterns.
//!
//! Every smell is a lead, not a verdict: each carries a confidence, and the
//! evidence line lets a reader (or a model) confirm it in seconds.

use regex::Regex;

use crate::lang::Language;
use crate::model::{AuditCategory, Confidence, Severity, Smell, SmellKind, TestLevel};
use crate::scan::{self, Lines, Syntax};
use crate::testfiles::{self, CaseSite, TestPatterns};

/// Which languages a rule applies to.
#[derive(Debug, Clone, Copy)]
enum Langs {
    Js,
    Python,
    Go,
    Rust,
    Jvm,
    DotNet,
    Ruby,
    Php,
}

impl Langs {
    fn includes(self, lang: Language) -> bool {
        use Language::*;
        match self {
            Self::Js => lang.is_js_family(),
            Self::Python => lang == Python,
            Self::Go => lang == Go,
            Self::Rust => lang == Rust,
            Self::Jvm => matches!(lang, Java | Kotlin | Groovy | Scala),
            Self::DotNet => matches!(lang, CSharp | FSharp),
            Self::Ruby => lang == Ruby,
            Self::Php => lang == Php,
        }
    }
}

struct Rule {
    kind: SmellKind,
    langs: Langs,
    re: Regex,
    confidence: Confidence,
    message: &'static str,
    /// Lowered to low confidence when the file fakes time or randomness.
    softened_by_fakes: bool,
}

pub struct SmellPatterns {
    rules: Vec<Rule>,
    fake_timers: Regex,
    fake_clock: Regex,
    seeded_random: Regex,
    catch_open: Regex,
    python_except: Regex,
    ruby_rescue: Regex,
    url: Regex,
    http_client: Regex,
    http_mocking: Regex,
}

impl SmellPatterns {
    pub fn compile() -> Result<Self, regex::Error> {
        use Confidence::*;
        use SmellKind::*;
        let table: &[(SmellKind, Langs, &str, Confidence, &str, bool)] = &[
            // Fixed waits.
            (
                FixedWait,
                Langs::Js,
                r"\bsetTimeout\s*\(\s*(?:resolve|res|r|done|next)\b",
                High,
                "Fixed wait: a promise around setTimeout races the code under test",
                true,
            ),
            (
                FixedWait,
                Langs::Js,
                r"\.waitForTimeout\s*\(",
                High,
                "Fixed wait: waitForTimeout instead of waiting for a condition",
                false,
            ),
            (
                FixedWait,
                Langs::Js,
                r"\bcy\.wait\(\s*\d",
                High,
                "Fixed wait: cy.wait with a number instead of an alias",
                false,
            ),
            (
                FixedWait,
                Langs::Js,
                r"\bsetTimeout\s*\(",
                Medium,
                "setTimeout in a test: a fixed delay is a race",
                true,
            ),
            (
                FixedWait,
                Langs::Js,
                r"\b(?:sleep|delay|wait)\s*\(\s*\d",
                Medium,
                "Fixed wait: sleeping a fixed time",
                true,
            ),
            (
                FixedWait,
                Langs::Python,
                r"\btime\.sleep\s*\(",
                High,
                "Fixed wait: time.sleep in a test",
                false,
            ),
            (
                FixedWait,
                Langs::Python,
                r"\basyncio\.sleep\s*\(\s*(?:0\.\d*[1-9]|[1-9])",
                Medium,
                "Fixed wait: asyncio.sleep in a test",
                false,
            ),
            (
                FixedWait,
                Langs::Jvm,
                r"\bThread\.sleep\s*\(|\bTimeUnit\.\w+\.sleep\s*\(",
                High,
                "Fixed wait: Thread.sleep in a test",
                false,
            ),
            (
                FixedWait,
                Langs::Jvm,
                r"\bdelay\s*\(\s*\d",
                Medium,
                "Fixed wait: delay in a test",
                false,
            ),
            (
                FixedWait,
                Langs::Go,
                r"\btime\.Sleep\s*\(",
                High,
                "Fixed wait: time.Sleep in a test",
                false,
            ),
            (
                FixedWait,
                Langs::Rust,
                r"\bthread::sleep\s*\(",
                High,
                "Fixed wait: thread::sleep in a test",
                false,
            ),
            (
                FixedWait,
                Langs::Rust,
                r"\btime::sleep\s*\(|\bsleep\s*\(\s*Duration",
                Medium,
                "Fixed wait: sleeping in an async test",
                false,
            ),
            (
                FixedWait,
                Langs::DotNet,
                r"\bThread\.Sleep\s*\(",
                High,
                "Fixed wait: Thread.Sleep in a test",
                false,
            ),
            (
                FixedWait,
                Langs::DotNet,
                r"\bTask\.Delay\s*\(",
                Medium,
                "Fixed wait: Task.Delay in a test",
                false,
            ),
            (
                FixedWait,
                Langs::Ruby,
                r"^\s*sleep[\s(]+\d",
                High,
                "Fixed wait: sleep in a test",
                false,
            ),
            (
                FixedWait,
                Langs::Php,
                r"\bu?sleep\s*\(",
                High,
                "Fixed wait: sleep in a test",
                false,
            ),
            // Focused tests.
            (
                FocusedTest,
                Langs::Js,
                r"\b(?:describe|it|test|context|suite|fixture)\.only\s*\(",
                High,
                "Focused test: .only makes the runner skip every other test",
                false,
            ),
            (
                FocusedTest,
                Langs::Js,
                r"^\s*f(?:it|describe|context)\s*\(",
                High,
                "Focused test: fit/fdescribe makes the runner skip every other test",
                false,
            ),
            (
                FocusedTest,
                Langs::Ruby,
                r#"^\s*f(?:it|describe|context)\s+['"]|\bfocus:\s*true\b|,\s*:focus\b"#,
                High,
                "Focused spec: the runner skips every other example",
                false,
            ),
            // Skipped tests.
            (
                SkippedTest,
                Langs::Js,
                r"\b(?:describe|it|test|context|suite)\.(?:skip|todo)\s*\(|^\s*x(?:it|describe|test|context)\s*\(",
                High,
                "Skipped test",
                false,
            ),
            (
                SkippedTest,
                Langs::Python,
                r"@pytest\.mark\.skip(?:if)?\b|@unittest\.skip\w*|\bpytest\.skip\s*\(|\bself\.skipTest\s*\(",
                High,
                "Skipped test",
                false,
            ),
            (
                SkippedTest,
                Langs::Jvm,
                r"@Disabled\b|@Ignore\b",
                High,
                "Disabled test",
                false,
            ),
            (
                SkippedTest,
                Langs::Go,
                r"\bt\.Skip(?:f|Now)?\s*\(",
                High,
                "Skipped test",
                false,
            ),
            (
                SkippedTest,
                Langs::Rust,
                r"^\s*#\[ignore\b",
                High,
                "Ignored test",
                false,
            ),
            (
                SkippedTest,
                Langs::DotNet,
                r#"\bSkip\s*=\s*"|\[Ignore\b"#,
                High,
                "Skipped test",
                false,
            ),
            (
                SkippedTest,
                Langs::Ruby,
                r"^\s*(?:xit|xdescribe|xcontext|xspecify)\b|^\s*(?:skip|pending)\b",
                High,
                "Skipped or pending spec",
                false,
            ),
            (
                SkippedTest,
                Langs::Php,
                r"\bmarkTest(?:Skipped|Incomplete)\s*\(",
                High,
                "Skipped test",
                false,
            ),
            // Randomness.
            (
                UncontrolledRandomness,
                Langs::Js,
                r"\bMath\.random\s*\(",
                Medium,
                "Unseeded randomness in a test",
                true,
            ),
            (
                UncontrolledRandomness,
                Langs::Python,
                r"\brandom\.(?:random|randint|randrange|choice|choices|shuffle|uniform|sample)\s*\(",
                Medium,
                "Unseeded randomness in a test",
                true,
            ),
            (
                UncontrolledRandomness,
                Langs::Go,
                r"\brand\.(?:Int|Intn|Int31|Int63|Float32|Float64|Perm|Shuffle)\w*\s*\(",
                Medium,
                "Unseeded randomness in a test",
                true,
            ),
            (
                UncontrolledRandomness,
                Langs::Jvm,
                r"\bnew Random\s*\(\s*\)|\bMath\.random\s*\(|\bThreadLocalRandom\.current\s*\(",
                Medium,
                "Unseeded randomness in a test",
                true,
            ),
            (
                UncontrolledRandomness,
                Langs::DotNet,
                r"\bnew Random\s*\(\s*\)|\bRandom\.Shared\b",
                Medium,
                "Unseeded randomness in a test",
                true,
            ),
            (
                UncontrolledRandomness,
                Langs::Rust,
                r"\brand::(?:random|thread_rng|rng)\b|\bthread_rng\s*\(",
                Medium,
                "Unseeded randomness in a test",
                true,
            ),
            (
                UncontrolledRandomness,
                Langs::Ruby,
                r"\bRandom\.rand\b|\brand\s*\(|\.shuffle\b",
                Medium,
                "Unseeded randomness in a test",
                true,
            ),
            (
                UncontrolledRandomness,
                Langs::Php,
                r"\b(?:mt_)?rand\s*\(|\brandom_int\s*\(",
                Medium,
                "Unseeded randomness in a test",
                true,
            ),
            // Wall clock.
            (
                UncontrolledTime,
                Langs::Js,
                r"\bDate\.now\s*\(\s*\)|\bnew Date\s*\(\s*\)",
                Medium,
                "Reads the real clock: the result depends on when the test runs",
                true,
            ),
            (
                UncontrolledTime,
                Langs::Python,
                r"\bdatetime\.(?:now|utcnow|today)\s*\(|\bdate\.today\s*\(|\btime\.time\s*\(",
                Medium,
                "Reads the real clock: the result depends on when the test runs",
                true,
            ),
            (
                UncontrolledTime,
                Langs::Jvm,
                r"\b(?:LocalDate|LocalDateTime|LocalTime|Instant|ZonedDateTime|OffsetDateTime)\.now\s*\(\s*\)|\bSystem\.currentTimeMillis\s*\(|\bnew Date\s*\(\s*\)",
                Medium,
                "Reads the real clock: the result depends on when the test runs",
                true,
            ),
            (
                UncontrolledTime,
                Langs::Go,
                r"\btime\.Now\s*\(\s*\)",
                Low,
                "Reads the real clock: the result may depend on when the test runs",
                true,
            ),
            (
                UncontrolledTime,
                Langs::DotNet,
                r"\bDateTime(?:Offset)?\.(?:Now|UtcNow|Today)\b",
                Medium,
                "Reads the real clock: the result depends on when the test runs",
                true,
            ),
            (
                UncontrolledTime,
                Langs::Rust,
                r"\b(?:SystemTime|Utc|Local)::now\s*\(",
                Medium,
                "Reads the real clock: the result depends on when the test runs",
                true,
            ),
            (
                UncontrolledTime,
                Langs::Ruby,
                r"\bTime\.(?:now|current)\b|\bDate\.today\b",
                Medium,
                "Reads the real clock: the result depends on when the test runs",
                true,
            ),
            (
                UncontrolledTime,
                Langs::Php,
                r"\btime\s*\(\s*\)|\bnew \\?DateTime(?:Immutable)?\s*\(\s*\)",
                Medium,
                "Reads the real clock: the result depends on when the test runs",
                true,
            ),
            // Swallowed promise rejections.
            (
                EmptyCatch,
                Langs::Js,
                r"\.catch\s*\(\s*(?:\(\s*\w*\s*\)|\w+)\s*=>\s*\{\s*\}\s*\)",
                High,
                "Empty .catch(): a rejection is swallowed",
                false,
            ),
            (
                EmptyCatch,
                Langs::Js,
                r"\.catch\s*\(\s*(?:\(\s*\w*\s*\)|\w+)\s*=>\s*(?:undefined|null)\s*\)",
                Medium,
                ".catch() discards the rejection: check the test asserts the outcome some other way",
                false,
            ),
            (
                EmptyCatch,
                Langs::Ruby,
                r"\brescue\s+nil\b",
                High,
                "rescue nil: the exception is swallowed",
                false,
            ),
        ];
        let mut rules = Vec::with_capacity(table.len());
        for &(kind, langs, pattern, confidence, message, softened_by_fakes) in table {
            rules.push(Rule {
                kind,
                langs,
                re: Regex::new(pattern)?,
                confidence,
                message,
                softened_by_fakes,
            });
        }
        Ok(Self {
            rules,
            fake_timers: Regex::new(
                r"useFakeTimers|FakeTimers|advanceTimersByTime|runAllTimers|clock\.tick\(|\bfakeAsync\b",
            )?,
            fake_clock: Regex::new(
                r"useFakeTimers|setSystemTime|mockdate|MockDate|timekeeper|freeze_?time|freezegun|time_machine|Clock\.fixed|Clock\.offset|MutableClock|FakeTimeProvider|TimeProvider|Timecop|travel_to|clockwork|benbjohnson/clock|mock_instant|time::pause|jest\.spyOn\(Date|vi\.spyOn\(Date",
            )?,
            seeded_random: Regex::new(
                r"faker\.seed|seedrandom|Math\.random\s*=|spyOn\(Math,\s*['\x22]random|random\.seed\(|Random\(\d|rand\.Seed\(|rand\.NewSource\(|setSeed\(|new Random\(\d|seed_from_u64|from_seed|srand\(|mt_srand\(",
            )?,
            catch_open: Regex::new(r"\bcatch\b\s*(?:\([^)]*\))?\s*\{")?,
            python_except: Regex::new(r"^\s*except\b[^:]*:\s*(?:#.*)?$")?,
            ruby_rescue: Regex::new(r"^\s*rescue\b[^\n]*$")?,
            url: Regex::new(r"https?://([A-Za-z0-9.-]+|\[[0-9a-fA-F:]+\])")?,
            http_client: Regex::new(
                r"\b(?:fetch|axios(?:\.\w+)?|got|superagent|request|https?\.(?:get|request)|requests\.(?:get|post|put|patch|delete|head)|httpx\.(?:get|post|put|patch|delete|AsyncClient|Client)|urlopen|http\.(?:Get|Post|Head|NewRequest)|HttpClient|RestTemplate|WebClient|reqwest|Net::HTTP|HTTParty|Faraday|curl_exec|file_get_contents|Guzzle)\b",
            )?,
            http_mocking: Regex::new(
                r"\bnock\b|\bmsw\b|setupServer|fetch-mock|fetchMock|jest\.mock\(\s*['\x22](?:axios|node-fetch)|\bresponses\b|httpretty|requests_mock|\brespx\b|\bvcr\b|cassette|WireMock|MockWebServer|httptest|wiremock|httpmock|mockito::Server|WebMock|\bVCR\b|Http::fake|MockHttpMessageHandler",
            )?,
        })
    }
}

/// What the smell detector needs to know about a test file.
pub struct TestFileContext<'a> {
    pub rel: &'a str,
    pub lang: Language,
    pub text: &'a str,
    pub level: TestLevel,
    pub cases: &'a [CaseSite],
}

pub fn detect(ctx: &TestFileContext<'_>, p: &SmellPatterns, tp: &TestPatterns) -> Vec<Smell> {
    let mut smells = Vec::new();
    let fake_timers = p.fake_timers.is_match(ctx.text);
    let fake_clock = p.fake_clock.is_match(ctx.text);
    let seeded = p.seeded_random.is_match(ctx.text);
    let mocks_http = p.http_mocking.is_match(ctx.text);

    for (index, line) in ctx.text.lines().enumerate() {
        let trimmed = line.trim_start();
        if is_comment(trimmed, ctx.lang) {
            continue;
        }
        let line_no = index + 1;
        // One smell per kind per line: the first, most specific rule wins.
        let mut seen: Vec<SmellKind> = Vec::new();
        for rule in &p.rules {
            if seen.contains(&rule.kind)
                || !rule.langs.includes(ctx.lang)
                || !rule.re.is_match(line)
            {
                continue;
            }
            seen.push(rule.kind);
            let faked = match rule.kind {
                SmellKind::FixedWait => fake_timers,
                SmellKind::UncontrolledTime => fake_clock,
                SmellKind::UncontrolledRandomness => seeded,
                _ => false,
            };
            let confidence = if rule.softened_by_fakes && faked {
                Confidence::Low
            } else {
                rule.confidence
            };
            smells.push(smell(
                ctx.rel,
                rule.kind,
                confidence,
                line_no,
                line,
                rule.message.to_string(),
            ));
        }

        if ctx.level == TestLevel::Unit
            && !mocks_http
            && let Some(host) = real_host_call(line, p)
        {
            smells.push(smell(
                ctx.rel,
                SmellKind::RealNetworkCall,
                Confidence::Medium,
                line_no,
                line,
                format!("A unit test calls a real host ({host}): it depends on the network"),
            ));
        }
    }

    empty_catches(ctx, p, &mut smells);
    no_assertions(ctx, tp, &mut smells);

    smells.sort_by_key(|s| (s.line, s.kind));
    smells.dedup_by(|a, b| a.line == b.line && a.kind == b.kind);
    smells
}

fn smell(
    rel: &str,
    kind: SmellKind,
    confidence: Confidence,
    line: usize,
    text: &str,
    message: String,
) -> Smell {
    Smell {
        kind,
        severity: severity(kind),
        confidence,
        audit_category: audit_category(kind),
        path: rel.to_string(),
        line,
        evidence: scan::evidence(text),
        message,
    }
}

pub fn severity(kind: SmellKind) -> Severity {
    match kind {
        SmellKind::FocusedTest | SmellKind::EmptyCatch => Severity::High,
        SmellKind::FixedWait
        | SmellKind::UncontrolledRandomness
        | SmellKind::NoAssertion
        | SmellKind::RealNetworkCall => Severity::Medium,
        SmellKind::SkippedTest | SmellKind::UncontrolledTime => Severity::Low,
    }
}

pub fn audit_category(kind: SmellKind) -> AuditCategory {
    match kind {
        SmellKind::FixedWait
        | SmellKind::UncontrolledRandomness
        | SmellKind::UncontrolledTime
        | SmellKind::RealNetworkCall => AuditCategory::FlakyTest,
        SmellKind::EmptyCatch | SmellKind::NoAssertion => AuditCategory::VacuousTest,
        SmellKind::FocusedTest => AuditCategory::Pipeline,
        SmellKind::SkippedTest => AuditCategory::TestShape,
    }
}

fn is_comment(trimmed: &str, lang: Language) -> bool {
    let syntax = Syntax::for_language(lang);
    (syntax.slash_comments
        && (trimmed.starts_with("//")
            || trimmed.starts_with("/*")
            || trimmed.starts_with("* ")
            || trimmed == "*"))
        || (syntax.hash_comments && trimmed.starts_with('#') && !trimmed.starts_with("#["))
}

/// The host of a real-network call on this line, if any.
fn real_host_call(line: &str, p: &SmellPatterns) -> Option<String> {
    if !p.http_client.is_match(line) {
        return None;
    }
    p.url
        .captures_iter(line)
        .filter_map(|c| c.get(1).map(|m| m.as_str().to_ascii_lowercase()))
        .find(|host| is_real_host(host))
}

fn is_real_host(host: &str) -> bool {
    let host = host.trim_end_matches('.');
    if host.starts_with('[') || !host.contains('.') {
        // IPv6 literals in tests are loopback in practice; dotless names are
        // docker-compose services or localhost.
        return false;
    }
    if host.starts_with("127.")
        || host == "0.0.0.0"
        || host.starts_with("10.")
        || host.starts_with("192.168.")
    {
        return false;
    }
    const RESERVED_SUFFIXES: &[&str] = &[
        ".test",
        ".local",
        ".localhost",
        ".invalid",
        ".example",
        ".internal",
    ];
    const RESERVED_HOSTS: &[&str] = &[
        "example.com",
        "example.org",
        "example.net",
        "www.w3.org",
        "json-schema.org",
        "schemas.xmlsoap.org",
        "schemas.microsoft.com",
        "xmlns.com",
    ];
    if RESERVED_SUFFIXES.iter().any(|s| host.ends_with(s)) {
        return false;
    }
    !RESERVED_HOSTS
        .iter()
        .any(|h| host == *h || host.ends_with(&format!(".{h}")))
}

fn empty_catches(ctx: &TestFileContext<'_>, p: &SmellPatterns, smells: &mut Vec<Smell>) {
    let syntax = Syntax::for_language(ctx.lang);
    let lines = Lines::new(ctx.text);
    match ctx.lang {
        Language::Python => {
            let all: Vec<&str> = ctx.text.lines().collect();
            for (i, line) in all.iter().enumerate() {
                if !p.python_except.is_match(line) {
                    continue;
                }
                let next = all[i + 1..]
                    .iter()
                    .map(|l| l.trim())
                    .find(|l| !l.is_empty() && !l.starts_with('#'));
                if matches!(next, Some("pass") | Some("...")) {
                    smells.push(smell(
                        ctx.rel,
                        SmellKind::EmptyCatch,
                        Confidence::High,
                        i + 1,
                        line,
                        "except: pass swallows the exception the test should assert".into(),
                    ));
                }
            }
        }
        Language::Ruby => {
            let all: Vec<&str> = ctx.text.lines().collect();
            for (i, line) in all.iter().enumerate() {
                if !p.ruby_rescue.is_match(line) || line.contains("rescue nil") {
                    continue;
                }
                let next = all[i + 1..]
                    .iter()
                    .map(|l| l.trim())
                    .find(|l| !l.is_empty() && !l.starts_with('#'));
                if next == Some("end") {
                    smells.push(smell(
                        ctx.rel,
                        SmellKind::EmptyCatch,
                        Confidence::High,
                        i + 1,
                        line,
                        "Empty rescue swallows the exception the test should assert".into(),
                    ));
                }
            }
        }
        Language::JavaScript
        | Language::TypeScript
        | Language::Java
        | Language::Kotlin
        | Language::Groovy
        | Language::Scala
        | Language::CSharp
        | Language::Php
        | Language::Dart
        | Language::Swift => {
            for m in p.catch_open.find_iter(ctx.text) {
                let open = m.end() - 1;
                let Some(close) = scan::matching_close(ctx.text, open, syntax) else {
                    continue;
                };
                let inner = &ctx.text[open + 1..close];
                if !scan::strip_slash_comments(inner).trim().is_empty() {
                    continue;
                }
                let line = lines.line_of(m.start());
                let comment = inner
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .map(|c| format!(" (only a comment: \"{}\")", scan::evidence(c)))
                    .unwrap_or_default();
                smells.push(smell(
                    ctx.rel,
                    SmellKind::EmptyCatch,
                    Confidence::High,
                    line,
                    scan::line_text(ctx.text, line),
                    format!(
                        "Empty catch block{comment}: the exception is swallowed, so the test passes whether or not it is thrown"
                    ),
                ));
            }
        }
        _ => {}
    }
}

fn no_assertions(ctx: &TestFileContext<'_>, tp: &TestPatterns, smells: &mut Vec<Smell>) {
    let skip_lines: Vec<usize> = smells
        .iter()
        .filter(|s| s.kind == SmellKind::SkippedTest)
        .map(|s| s.line)
        .collect();
    let lines: Vec<&str> = ctx.text.lines().collect();
    let offsets = Lines::new(ctx.text);
    for case in ctx.cases {
        if case.skipped {
            continue;
        }
        let Some((_, body_end)) = case.body else {
            continue;
        };
        // A skip inside the body (`t.Skip`) or in the attributes above the
        // declaration (`@Disabled`, `#[ignore]`, `@pytest.mark.skip`).
        let mut first = case.line;
        while first > 1 {
            let above = lines.get(first - 2).map_or("", |l| l.trim_start());
            if above.starts_with('@') || above.starts_with("#[") || above.starts_with('[') {
                first -= 1;
            } else {
                break;
            }
        }
        let last = offsets.line_of(body_end.saturating_sub(1));
        if skip_lines.iter().any(|&l| l >= first && l <= last) {
            continue;
        }
        if testfiles::case_asserts(ctx.text, case, ctx.lang, tp) != Some(false) {
            continue;
        }
        // UI runners assert implicitly when a locator is missing; Rust tests
        // pass by not panicking. Both make "no assertion" a weaker signal.
        let confidence = if ctx.level == TestLevel::E2e || ctx.lang == Language::Rust {
            Confidence::Low
        } else {
            Confidence::Medium
        };
        smells.push(smell(
            ctx.rel,
            SmellKind::NoAssertion,
            confidence,
            case.line,
            scan::line_text(ctx.text, case.line),
            "No assertion found in this test: it passes as long as nothing throws".into(),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_hosts_exclude_reserved_and_local_names() {
        assert!(is_real_host("api.github.com"));
        assert!(!is_real_host("localhost"));
        assert!(!is_real_host("127.0.0.1"));
        assert!(!is_real_host("api.example.com"));
        assert!(!is_real_host("shop.test"));
        assert!(!is_real_host("db"));
        assert!(!is_real_host("[::1]"));
    }

    #[test]
    fn rust_attributes_are_not_comments() {
        assert!(!is_comment("#[ignore]", Language::Rust));
        assert!(is_comment("# note", Language::Python));
        assert!(is_comment("// note", Language::JavaScript));
    }
}
