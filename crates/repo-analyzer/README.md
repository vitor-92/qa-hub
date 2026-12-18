# qa-hub-repo-analyzer

A fast, deterministic, static inventory of a repository's tests: what is
tested, how, what looks fragile, and what has no test at all. It is a Rust
library with a thin binary, `qa-analyze`.

The `audit-repository` agent task can run `qa-analyze <dir> --json` before
the model reads the code, and pass the result in as facts. Counting files,
cases and `setTimeout` calls is work the model does slowly and
non-deterministically. Here it takes milliseconds (about 65 ms for the whole
QA Hub repository with a release build, most of it compiling the patterns),
and every fact carries a `file:line` that anyone can check.

```sh
cargo run -p qa-hub-repo-analyzer -- apps/agents/evals/fixtures/repos/tiny-shop
cargo run -p qa-hub-repo-analyzer -- . --json
```

```text
qa-analyze 0.1.0: apps/agents/evals/fixtures/repos/tiny-shop (7 files seen, 6 analyzed, 51 ms)
Languages: JavaScript (5 files, 78 code lines)
Tests: 2 files, 6 cases (unit 2 files/6 cases)
Frameworks: node:test
Tooling: none found
CI: none found
  test command: node --test test/  [package.json#scripts.test]
Smells: 3 (1 high, 2 medium, 0 low)
  high emptyCatch test/cart.test.js:33  } catch {
  medium fixedWait test/cart.test.js:25  await new Promise((resolve) => setTimeout(resolve, 100));
  medium noAssertion test/cart.test.js:29  test("rejects a non-positive quantity", () => {
Likely untested modules (name heuristic): 1
  src/refunds.js (11 code lines)
```

## Command line

```text
qa-analyze <dir> [--json] [--compact] [--coverage <file> [--coverage-format <fmt>]]...
                 [--no-coverage-discovery] [--max-untested <n>] [--max-file-size <bytes>]
```

Exit codes: `0` success, `1` analysis failure (missing root, unreadable or
unparseable `--coverage` file), `2` usage error.

## Library

```rust
use qa_hub_repo_analyzer::{analyze, parse_coverage, CoverageFormat, Options};

let report = analyze(path, &Options::default())?;        // Result<Report, Error>
let coverage = parse_coverage(bytes, Some(CoverageFormat::Lcov))?; // or None to sniff
```

`parse_coverage` takes bytes, so the API can later parse an uploaded report
with the same code. `render_summary(&report)` gives the text above.

## What it detects

| Area | How |
|---|---|
| Walk | `.gitignore`, `.ignore` and `.git/info/exclude` inside the root. Never descends into `node_modules`, `target`, `dist`, `build`, `.venv`, `venv`, `vendor`, caches and similar. Skips binaries (a NUL in the first 8 KiB) and files over 1 MiB. Files are processed in parallel with rayon. |
| Languages | By extension, with total lines and code lines (non-blank, not only a comment). |
| Test files | JS/TS `*.test.*`, `*.spec.*`, `*.cy.*`, `__tests__/`, `cypress/`, `e2e/`, `playwright/`, `test(s)/`; Python `test_*.py`, `*_test.py`, `tests/`; Go `*_test.go`; Rust `tests/*.rs` and inline `#[cfg(test)]` modules; Java/Kotlin/Groovy/Scala `src/test/`, `*Test`, `*Tests`, `*IT`; C# `*Tests.cs`, `*.Tests/` projects; Ruby `*_spec.rb`, `*_test.rb`; PHP `*Test.php`; Swift, Dart, Elixir by name. A file in a test directory counts only if it declares a test case; otherwise it is a helper. |
| Test cases | `it(` / `test(` (with `.only`, `.skip`, `.each`...), `def test_`, `func Test`/`Fuzz`, `#[test]` / `#[tokio::test]` / `#[rstest]`, `@Test` / `@ParameterizedTest`, `[Fact]` / `[Theory]` / `[Test]` (one per attribute group), `it '...' do`, PHPUnit `test*` methods and `@test`. |
| Levels | `unit`, `integration`, `e2e`. Path hints first (`e2e/`, `cypress/`, `*.integration.test.ts`, `*IT.java`, `integration/`), then content (`@playwright/test`, `cy.visit`, `supertest`, `testcontainers`, `@SpringBootTest`, `WebApplicationFactory`, `#[sqlx::test]`), then convention (Cargo's `tests/` is integration), else unit. `levelBasis` says which. |
| Frameworks | `package.json` dependencies and scripts (parsed as JSON); `pyproject.toml`, `requirements*.txt`, `setup.cfg`, `tox.ini`, `Pipfile`; `Cargo.toml`; `go.mod`; `pom.xml`, `build.gradle(.kts)`; `*.csproj`; `Gemfile`; `composer.json`; config files (`jest.config.*`, `playwright.config.*`, `pytest.ini`, `phpunit.xml`...); and imports in the test files themselves. |
| Tooling | Coverage (nyc, c8, Vitest coverage, pytest-cov, coverage.py, JaCoCo, coverlet, SimpleCov, Codecov...), linters, formatters, type checkers, mutation testing, pre-commit hooks. |
| Test commands | `package.json` scripts named or shaped like tests, Makefile/justfile lines, CI steps. |
| CI | GitHub Actions, GitLab CI, CircleCI, Azure Pipelines, Jenkins, Bitbucket, Travis. For GitHub workflows the `run:` steps (including `run: \|` blocks) are read and matched against test commands, and the `on:` triggers are listed. Coverage uploads are flagged. |
| Smells | See below. Only test files are checked. |
| Untested modules | Source modules with no test matched by name or import, ranked by code lines. A heuristic, labeled as one. |
| Coverage | lcov, Cobertura XML, JaCoCo XML, Go coverprofile, Istanbul `coverage-summary.json` and `coverage-final.json`, merged into one model. Found at common paths (`coverage/lcov.info`, `target/site/jacoco/jacoco.xml`, `coverage.out`...) even when gitignored, or given with `--coverage`. |

### Smells

| Kind | Examples | Severity | Audit category |
|---|---|---|---|
| `fixedWait` | `setTimeout` in a test, `waitForTimeout`, `cy.wait(500)`, `time.sleep`, `Thread.sleep`, `time.Sleep`, `thread::sleep`, `Task.Delay` | medium | `flaky_test` |
| `focusedTest` | `.only`, `fit`, `fdescribe`, RSpec `focus: true` | high | `pipeline` |
| `skippedTest` | `.skip`, `xit`, `@pytest.mark.skip`, `@Disabled`, `@Ignore`, `t.Skip`, `#[ignore]`, `Skip = "..."`, `markTestSkipped` | low | `test_shape` |
| `uncontrolledRandomness` | `Math.random`, `random.randint`, `new Random()`, `rand.Intn` | medium | `flaky_test` |
| `uncontrolledTime` | `Date.now()`, `new Date()`, `datetime.now()`, `Instant.now()`, `DateTime.Now`, `time.Now()` | low | `flaky_test` |
| `emptyCatch` | a `catch` block holding only comments, `except: pass`, an empty `rescue`, `.catch(() => {})` | high | `vacuous_test` |
| `noAssertion` | a test case whose body has no `assert`/`expect`/`verify`/`should`, `t.Error`, `panic!`... | medium | `vacuous_test` |
| `realNetworkCall` | a unit test calling `fetch`/`requests.get`/`HttpClient`... with a non-reserved host | medium | `flaky_test` |

Every smell has a `confidence` (`high`, `medium`, `low`) and the source line
as `evidence`, trimmed to 160 characters. Confidence drops when the file uses
fake timers, a fake clock or a seeded generator, for end-to-end tests (UI
runners assert implicitly) and for Rust tests (they pass by not panicking).
Network calls are not reported when the file uses an HTTP mocking library
(nock, msw, responses, WireMock, httptest...), or for hosts such as
`localhost`, private addresses and `example.com`.

## Output

`--json` prints one document. Keys are camelCase, enums are camelCase strings
(the audit category is snake_case, to match `RepoAudit`), and every list is
sorted, so two runs over the same tree give identical bytes apart from
`elapsedMs`.

```jsonc
{
  "schemaVersion": 1,
  "analyzerVersion": "0.1.0",
  "root": "path as given",
  "elapsedMs": 64,
  "summary": { "filesSeen", "filesScanned", "filesSkipped": { "tooLarge", "binary", "symlink", "outsideRoot", "unreadable" },
               "sourceFiles", "testFiles", "testCases", "smells", "untestedModules" },
  "languages": [{ "name", "files", "lines", "codeLines" }],
  "tests": {
    "byLevel": [{ "level": "unit|integration|e2e", "testFiles", "testCases" }],
    "inlineTestModules": 0,
    "files": [{ "path", "language", "level", "levelBasis", "framework", "cases", "inline" }]
  },
  "frameworks": [{ "name", "ecosystem", "evidence": ["package.json (devDependencies)", "used in 3 test files"] }],
  "tooling": [{ "name", "category": "coverage|linter|formatter|typeChecker|mutation|preCommit|testRunner", "evidence" }],
  "testCommands": [{ "command", "source": "package.json#scripts.test | .github/workflows/ci.yml:23" }],
  "ci": { "providers": ["githubActions"], "runsTests": true,
          "files": [{ "provider", "path", "triggers", "runsTests", "testCommands", "uploadsCoverage" }] },
  "smells": [{ "kind", "severity", "confidence", "auditCategory", "path", "line", "evidence", "message" }],
  "untestedModules": { "heuristic": true, "method": "...", "total": 12, "items": [{ "path", "language", "codeLines" }] },
  "coverage": [{ "source", "format", "metric": "lines|statements",
                 "totals": { "linesFound", "linesHit", "linePercent", "branchesFound", "branchesHit", "branchPercent" },
                 "files": [{ "path", "linesFound", "linesHit", "branchesFound", "branchesHit" }] }],
  "warnings": []
}
```

How it maps to `RepoAudit` (`apps/agents/src/domain/repo-audit.ts`):
`languages`, `frameworks` and `testCommands` fill `stack`; `tests.byLevel`
fills `inventory` (`e2e` is the audit's `ui`); `untestedModules.items` are
candidates for `untestedModules`; `smells` are candidate `findings` in their
`auditCategory` with ready-made `evidence`; a CI that never runs tests is a
`pipeline` finding; missing coverage tooling is a `tooling` finding. The model
still judges risk and impact: the analyzer only says where to look.

## Safety

The repository is untrusted input ([ADR 0006](../../docs/adr/0006-untrusted-repositories.md)).

- Nothing from the repository is executed: no build scripts, no test runs, no
  package managers. Manifests are read as text.
- Symlinks are never followed, and every file is canonicalized and checked to
  be inside the root before it is opened. That also covers Windows junctions.
- `.gitignore` files above the root and the user's global excludes are not
  read, so the result depends on the tree alone.
- Files over 1 MiB and coverage reports over 32 MiB are skipped. Bracket
  matching stops after 128 KiB, so a malformed file cannot make it quadratic.
- XML is streamed with quick-xml: no DTD is loaded and only the five
  predefined entities are expanded.
- A `--coverage` file is read where the caller says: it is the caller's input,
  not the repository's.

## Heuristics and their limits

The analyzer is fast and predictable because it guesses. Each guess is visible
in the output and labeled.

- **Regex, not a parser.** Patterns run per line, or over a block found by
  bracket matching that skips strings and comments roughly. Code inside
  string literals can match: this crate's own test fixtures, which embed
  JavaScript in Rust strings, show up as smells when it analyzes itself.
  Unusual formatting (a test declaration split across lines, a macro that
  generates tests) can be missed.
- **Test cases are declarations.** A parameterized test counts once;
  `test.each` tables are not expanded; tests generated at runtime are invisible.
- **Levels come from names and imports.** A "unit" test that boots a database
  through a helper is still unit unless its path or imports say otherwise.
- **Assertions are words.** A test that asserts through a helper named
  `checkTotal()` is reported as `noAssertion` (Go tests that pass `t` to a
  helper are exempt). One that mentions `expected.length` is not.
- **Untested modules are name matches.** `cart.ts` counts as tested if any test
  is named after `cart` or imports it, even if that test never calls it; a
  module tested through an HTTP endpoint is listed as untested. Two modules
  with the same name share their tests. Files under `scripts/`, `docs/`,
  `examples/`, `migrations/`, config files and modules under 5 code lines are
  left out.
- **Manifests are matched, not resolved.** A dependency mentioned in a comment
  counts; a version or a workspace inheritance is not checked.
- **CI is grepped.** A step that calls `make ci` which runs the tests is not
  recognized as running tests; reusable workflows are not followed.
- **Code lines are approximate.** A comment marker inside a string confuses the
  counter; Python docstrings count as code.

## Why regex and not tree-sitter

tree-sitter would give real syntax trees, and fewer false positives in
strings and comments. It was left out on purpose:

- **Build cost.** Every grammar is C compiled through `cc`. A dozen grammars
  add minutes to a cold build, need a C toolchain on every developer machine
  and CI image, and enlarge the binary. This crate builds in seconds from pure
  Rust.
- **Breadth over depth.** The inventory needs shallow facts from many
  ecosystems: file names, declarations, a handful of calls. A table of
  patterns covers a new language in a few lines. A grammar covers it in
  queries per language.
- **The output is a lead, not a verdict.** Every fact carries a line number
  and a confidence, and the model (or a reviewer) reads the code before
  reporting it. A precise parser would not remove that step.
- **Robustness.** Patterns degrade gracefully on code that does not parse,
  such as templated files, syntax newer than a grammar, or partial checkouts.

If false positives start to cost more than these benefits, the per-language
functions in `testfiles.rs` and `smells.rs` are the seam where a parser
would go.

## Development

```sh
cargo fmt --all
cargo clippy -p qa-hub-repo-analyzer --all-targets -- -D warnings
cargo test -p qa-hub-repo-analyzer
```

Integration tests in `tests/it/` build small fixture repositories in temp
directories: one per ecosystem, every smell per language, every coverage
format, `.gitignore` handling, symlink and junction escapes (symlinks are
skipped when the OS refuses to create them), CRLF files, determinism and the
binary's exit codes. One test runs against the eval fixture
`apps/agents/evals/fixtures/repos/tiny-shop` and requires the sleep race, the
swallowed exception and the untested refund module to be found.
