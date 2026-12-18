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
- Test cycles and executions: cycles scoped by selection, folder or filter
  with pinned case versions, an execution player with keyboard shortcuts,
  evidence on S3, disk or memory, defect links, re-runs with history, bug
  reports in Markdown; reports for a cycle, the project trend, requirement
  coverage and flaky cases; real dashboard stats; demo cycles in the seed.
- AI in the product: agent runs through the API (permissions, run history in
  Postgres, live progress over server-sent events); AI Studio (test cases
  from a requirement, reviewed and saved to the library; test documents);
  Repo Quality (audit with measured facts and AI findings, test plan, test
  cases from the code, score history); replay demo mode.
- Jira and Confluence (verified against a mock Atlassian server, not a live
  site yet): encrypted credentials per workspace, per-project settings, Jira
  bugs from failed executions with evidence, an issue picker and live status
  on test cases, cases pushed as Jira issues; a Docs module with a Markdown
  editor, documents from cycle reports and AI Studio, and publishing to
  Confluence with conflict detection.

## Next: AI in the product

- Deterministic repository analyzer in Rust (tree-sitter, parallel file
  walking, coverage report parsing for lcov, Cobertura and JaCoCo) so counts
  come from code, and the model spends its effort on judgement.
- Model-graded eval rubrics and variance runs.

## Then: test management

Modeled on what teams use Zephyr Scale for:

- test case library, the rest: components, attachments, custom fields,
  traceability reports from links to requirements;
- test plans grouping cycles, and cycles cloned from an earlier one;
- reports: defect density, time per case, PDF export;
- a sweeper for orphaned evidence objects;
- import from Zephyr exports (CSV import is done).

## Then: test data

Generators in the spirit of 4Devs, implemented in Rust and compiled to
WebAssembly so they run in the browser offline and on the server in bulk:
CPF, CNPJ, RG, CNH, voter ID, PIS, RENAVAM, vehicle plates, bank accounts
with check digits, credit card numbers (Luhn), addresses and CEP, people and
companies, plus validators for each. Bulk export to CSV and JSON.

## Then: integrations and docs

- Jira: OAuth 2.0 (3LO) as an alternative to API tokens, webhooks instead of
  polling for status, Xray or Zephyr test issue types.
- Confluence: pull edits made in Confluence back into QA Hub.
- GitHub: repository connection for audits, PR comments with test plans.
