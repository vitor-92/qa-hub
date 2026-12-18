//! CI configuration: which providers, and whether a step runs tests.
//!
//! GitHub workflows are read structurally enough to find `run:` steps,
//! including block scalars, and the `on:` triggers. Other providers are
//! scanned line by line for test commands. No YAML parser: the files are
//! small and only commands are needed.

use regex::Regex;

use crate::model::{CiFile, CiProvider, TestCommand};
use crate::scan;

/// The CI provider a path belongs to, if any.
pub fn provider(rel: &str) -> Option<CiProvider> {
    let lower = rel.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    let yaml = lower.ends_with(".yml") || lower.ends_with(".yaml");
    let provider = if lower.starts_with(".github/workflows/") && yaml {
        CiProvider::GithubActions
    } else if lower == ".gitlab-ci.yml" || (lower.starts_with(".gitlab/ci/") && yaml) {
        CiProvider::GitlabCi
    } else if lower == ".circleci/config.yml" || lower == ".circleci/config.yaml" {
        CiProvider::CircleCi
    } else if (name.starts_with("azure-pipelines") && yaml)
        || (lower.starts_with(".azure-pipelines/") && yaml)
    {
        CiProvider::AzurePipelines
    } else if name == "jenkinsfile" || name.ends_with(".jenkinsfile") {
        CiProvider::Jenkins
    } else if lower == "bitbucket-pipelines.yml" {
        CiProvider::BitbucketPipelines
    } else if lower == ".travis.yml" {
        CiProvider::TravisCi
    } else {
        return None;
    };
    Some(provider)
}

pub struct CiPatterns {
    run_key: Regex,
    on_key: Regex,
    test_action: Regex,
    coverage_upload: Regex,
}

impl CiPatterns {
    pub fn compile() -> Result<Self, regex::Error> {
        Ok(Self {
            run_key: Regex::new(r"^(\s*(?:-\s+)?)run:\s*(.*)$")?,
            on_key: Regex::new(r#"^(?:on|"on"|'on'|true):\s*(.*)$"#)?,
            test_action: Regex::new(
                r"uses:\s*(?:cypress-io/github-action|microsoft/playwright-github-action)",
            )?,
            coverage_upload: Regex::new(
                r"(?i)codecov|coveralls|sonarcloud|sonarqube|--coverage\b|coverage-report|upload.*coverage|coverage.*upload|lcov",
            )?,
        })
    }
}

/// Reads one CI file.
pub fn analyze(
    rel: &str,
    provider: CiProvider,
    text: &str,
    p: &CiPatterns,
    test_command: &Regex,
) -> CiFile {
    let commands: Vec<(usize, String)> = match provider {
        CiProvider::GithubActions => github_run_lines(text, p),
        _ => text
            .lines()
            .enumerate()
            .map(|(i, l)| (i + 1, strip_list_marker(l).to_string()))
            .filter(|(_, l)| !l.is_empty() && !l.starts_with('#') && !l.starts_with("//"))
            .collect(),
    };
    let mut found: Vec<(usize, String)> = commands
        .into_iter()
        .filter(|(_, cmd)| test_command.is_match(cmd))
        .collect();
    if provider == CiProvider::GithubActions {
        found.extend(
            text.lines()
                .enumerate()
                .filter(|(_, line)| p.test_action.is_match(line))
                .map(|(i, line)| (i + 1, line.trim().to_string())),
        );
    }
    // In file order.
    found.sort();
    let test_commands: Vec<TestCommand> = found
        .into_iter()
        .map(|(line, cmd)| TestCommand {
            command: scan::evidence(&cmd),
            source: format!("{rel}:{line}"),
        })
        .collect();
    let triggers = if provider == CiProvider::GithubActions {
        github_triggers(text, p)
    } else {
        Vec::new()
    };
    let uploads_coverage = text
        .lines()
        .any(|l| !l.trim_start().starts_with('#') && p.coverage_upload.is_match(l));
    CiFile {
        provider,
        path: rel.to_string(),
        triggers,
        runs_tests: !test_commands.is_empty(),
        test_commands,
        uploads_coverage,
    }
}

fn strip_list_marker(line: &str) -> &str {
    let t = line.trim();
    let t = t.strip_prefix("- ").unwrap_or(t);
    let t = t.strip_prefix("script:").unwrap_or(t).trim();
    t.trim_matches(|c| c == '"' || c == '\'')
}

/// Every command line inside `run:` steps, with its 1-based line number.
fn github_run_lines(text: &str, p: &CiPatterns) -> Vec<(usize, String)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let Some(c) = p.run_key.captures(lines[i]) else {
            i += 1;
            continue;
        };
        let key_indent = c.get(1).map_or(0, |m| m.as_str().len());
        let value = c.get(2).map_or("", |m| m.as_str()).trim();
        if value.starts_with('|') || value.starts_with('>') {
            let mut j = i + 1;
            while j < lines.len() {
                let line = lines[j];
                if !line.trim().is_empty() && scan::indent(line) <= key_indent {
                    break;
                }
                let cmd = line.trim();
                if !cmd.is_empty() && !cmd.starts_with('#') {
                    out.push((j + 1, cmd.to_string()));
                }
                j += 1;
            }
            i = j;
        } else {
            let cmd = value.trim_matches(|ch| ch == '"' || ch == '\'');
            if !cmd.is_empty() {
                out.push((i + 1, cmd.to_string()));
            }
            i += 1;
        }
    }
    out
}

/// The events under `on:`.
fn github_triggers(text: &str, p: &CiPatterns) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let Some(start) = lines.iter().position(|l| p.on_key.is_match(l)) else {
        return Vec::new();
    };
    let inline = p
        .on_key
        .captures(lines[start])
        .and_then(|c| c.get(1))
        .map_or("", |m| m.as_str())
        .trim();
    let mut triggers: Vec<String> = if !inline.is_empty() && !inline.starts_with('#') {
        inline
            .trim_matches(|c| c == '[' || c == ']')
            .split(',')
            .map(|s| s.trim().trim_matches(|c| c == '"' || c == '\'').to_string())
            .filter(|s| !s.is_empty())
            .collect()
    } else {
        let block: Vec<&str> = lines[start + 1..]
            .iter()
            .take_while(|l| l.trim().is_empty() || l.starts_with(' ') || l.starts_with('\t'))
            .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
            .copied()
            .collect();
        let min_indent = block.iter().map(|l| scan::indent(l)).min().unwrap_or(0);
        block
            .iter()
            .filter(|l| scan::indent(l) == min_indent)
            .map(|l| {
                let t = l.trim().trim_start_matches("- ");
                t.split(':').next().unwrap_or(t).trim().to_string()
            })
            .filter(|s| !s.is_empty())
            .collect()
    };
    triggers.sort();
    triggers.dedup();
    triggers
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifests::ManifestPatterns;

    const WORKFLOW: &str = "name: ci
on:
  push:
    branches: [main]
  pull_request:
jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: pnpm install
      - name: Test
        run: |
          pnpm lint
          pnpm test -- --coverage
      - run: cargo test --workspace
      - uses: codecov/codecov-action@v5
";

    #[test]
    fn finds_github_test_steps_and_triggers() {
        let p = CiPatterns::compile().unwrap();
        let m = ManifestPatterns::compile().unwrap();
        let file = analyze(
            ".github/workflows/ci.yml",
            CiProvider::GithubActions,
            WORKFLOW,
            &p,
            &m.test_command,
        );
        assert_eq!(file.triggers, ["pull_request", "push"]);
        assert!(file.runs_tests);
        assert!(file.uploads_coverage);
        let sources: Vec<_> = file
            .test_commands
            .iter()
            .map(|c| c.source.as_str())
            .collect();
        assert_eq!(
            sources,
            [".github/workflows/ci.yml:15", ".github/workflows/ci.yml:16"]
        );
    }

    #[test]
    fn inline_triggers_and_no_tests() {
        let p = CiPatterns::compile().unwrap();
        let m = ManifestPatterns::compile().unwrap();
        let text =
            "on: [push, pull_request]\njobs:\n  b:\n    steps:\n      - run: npm run build\n";
        let file = analyze(
            ".github/workflows/b.yml",
            CiProvider::GithubActions,
            text,
            &p,
            &m.test_command,
        );
        assert_eq!(file.triggers, ["pull_request", "push"]);
        assert!(!file.runs_tests);
    }

    #[test]
    fn detects_providers_by_path() {
        assert_eq!(
            provider(".github/workflows/ci.yml"),
            Some(CiProvider::GithubActions)
        );
        assert_eq!(provider(".gitlab-ci.yml"), Some(CiProvider::GitlabCi));
        assert_eq!(provider(".circleci/config.yml"), Some(CiProvider::CircleCi));
        assert_eq!(
            provider("azure-pipelines.yml"),
            Some(CiProvider::AzurePipelines)
        );
        assert_eq!(provider("Jenkinsfile"), Some(CiProvider::Jenkins));
        assert_eq!(provider("ci/Jenkinsfile"), Some(CiProvider::Jenkins));
        assert_eq!(provider("src/workflows/ci.yml"), None);
    }
}
