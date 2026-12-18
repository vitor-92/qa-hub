//! CI providers and whether they run tests.

use qa_hub_repo_analyzer::CiProvider;

use crate::{repo, run};

#[test]
fn detects_providers_and_test_steps() {
    let dir = repo(&[
        (
            ".github/workflows/ci.yml",
            "name: CI\non:\n  pull_request:\n  push:\n    branches: [main]\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n      - name: Test\n        run: |\n          npm ci\n          npm test -- --coverage\n      - uses: codecov/codecov-action@v5\n",
        ),
        (
            ".github/workflows/release.yml",
            "on: workflow_dispatch\njobs:\n  r:\n    steps:\n      - run: npm run build\n",
        ),
        (".gitlab-ci.yml", "test:\n  script:\n    - pytest -q\n"),
        (
            ".circleci/config.yml",
            "jobs:\n  build:\n    steps:\n      - run: go test ./...\n",
        ),
        ("azure-pipelines.yml", "steps:\n  - script: dotnet build\n"),
        (
            "Jenkinsfile",
            "pipeline {\n  stages {\n    stage('Test') { steps { sh 'mvn -B verify' } }\n  }\n}\n",
        ),
    ]);
    let r = run(&dir);
    assert_eq!(
        r.ci.providers,
        [
            CiProvider::GithubActions,
            CiProvider::GitlabCi,
            CiProvider::CircleCi,
            CiProvider::AzurePipelines,
            CiProvider::Jenkins
        ]
    );
    assert!(r.ci.runs_tests);
    let by_path = |p: &str| r.ci.files.iter().find(|f| f.path == p).unwrap();

    let ci = by_path(".github/workflows/ci.yml");
    assert!(ci.runs_tests && ci.uploads_coverage);
    assert_eq!(ci.triggers, ["pull_request", "push"]);
    assert_eq!(ci.test_commands[0].command, "npm test -- --coverage");
    assert_eq!(ci.test_commands[0].source, ".github/workflows/ci.yml:14");

    let release = by_path(".github/workflows/release.yml");
    assert!(!release.runs_tests);
    assert_eq!(release.triggers, ["workflow_dispatch"]);

    assert!(by_path(".gitlab-ci.yml").runs_tests);
    assert!(by_path(".circleci/config.yml").runs_tests);
    assert!(!by_path("azure-pipelines.yml").runs_tests);
    assert!(by_path("Jenkinsfile").runs_tests);

    // CI commands feed the repository-wide list.
    assert!(r.test_commands.iter().any(|c| c.command == "pytest -q"));
    assert!(r.tooling.iter().any(|t| t.name == "coverage upload in CI"));
}

#[test]
fn no_ci() {
    let dir = repo(&[("src/a.js", "export const a = 1;\n")]);
    let r = run(&dir);
    assert!(r.ci.providers.is_empty());
    assert!(!r.ci.runs_tests);
}
