# Roadmap

Built in this order: what makes QA Hub different first, then the core
product around it.

## Done

- Monorepo, CI, Docker Compose, generated API contract.
- Rust API: accounts, sessions, workspaces, projects, RBAC, audit log.
- Web shell with authentication and i18n (EN, PT-BR).
- Agent service with Claude Code, Codex and Ollama providers; four QA tasks;
  QA skills and subagents as a Claude Code plugin; evals.
- Test case library: folders, cases with steps and links, immutable version
  history with comparison and restore, optimistic concurrency, filters and
  bulk edits, CSV import and export, demo library in the seed.

## Next: AI in the product

- API endpoints for agent runs: permission check, run history in Postgres,
  live progress in the web app over server-sent events.
- AI Studio screen: generate test cases from a requirement or a repository,
  review and edit them, save them to the test case library.
- Repo Quality screen: connect a GitHub repository, run an audit, show the
  findings and reliability score, generate a test plan from it.
- Deterministic repository analyzer in Rust (tree-sitter, parallel file
  walking, coverage report parsing for lcov, Cobertura and JaCoCo) so counts
  come from code, and the model spends its effort on judgement.
- Model-graded eval rubrics and variance runs.

## Then: test management

Modeled on what teams use Zephyr Scale for:

- test case library, the rest: components, attachments, custom fields,
  traceability reports from links to requirements;
- test cycles and plans: scope by folder or query, assign testers,
  environments and builds;
- execution: step-by-step results, evidence images and files (MinIO), defects
  linked to executions, re-runs and history;
- reports: execution progress, pass rate over time, coverage by requirement,
  defect density, flaky case detection;
- import from Zephyr exports (CSV import is done).

## Then: test data

Generators in the spirit of 4Devs, implemented in Rust and compiled to
WebAssembly so they run in the browser offline and on the server in bulk:
CPF, CNPJ, RG, CNH, voter ID, PIS, RENAVAM, vehicle plates, bank accounts
with check digits, credit card numbers (Luhn), addresses and CEP, people and
companies, plus validators for each. Bulk export to CSV and JSON.

## Then: integrations and docs

- Jira: create issues from failed executions, link test cases to stories,
  sync status.
- Confluence: author test strategies and reports in QA Hub, publish and keep
  pages in sync.
- GitHub: repository connection for audits, PR comments with test plans.
