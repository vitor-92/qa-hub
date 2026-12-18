# QA Hub

**A workspace for QA engineers: AI-assisted test design and repository
quality analysis, test management, test data and integrations, in one
self-hosted app.**

QA work is spread across a test management tool, a data generator website,
Jira, Confluence, the code repository and, lately, an AI chat window that
knows nothing about any of them. QA Hub brings those together and puts AI
agents to work on the parts that are slow to do by hand: reading a
repository to find what is not tested, judging whether the existing tests can
be trusted, and turning requirements or code into executable test cases.

> Status: every module works end to end: AI Studio and Repo Quality, test
> management (case library, cycles, executions with evidence, reports), test
> data, and Jira and Confluence with a Docs module (see
> [what works today](#what-works-today)). The Atlassian integrations are
> verified against a mock Atlassian server, not a live site yet. What comes
> next is in the [roadmap](docs/roadmap.md).

| | |
|---|---|
| ![Execution player with step results, a screenshot attached to a failed step and a linked Jira defect](docs/screenshots/execution-player.png) | ![A test cycle with its stacked progress bar, pass rate and executions](docs/screenshots/test-cycle.png) |
| ![Dashboard of the seeded "Acme QA" workspace with active cycles, the latest pass rate and flaky cases](docs/screenshots/dashboard.png) | ![Test case library with the folder tree, filters and the case table](docs/screenshots/test-cases.png) |
| ![AI Studio review step: generated test cases as editable cards before they are saved to the library](docs/screenshots/ai-studio-review.png) | ![Repo Quality: measured facts from qa-analyze next to the AI's assessment](docs/screenshots/repo-quality-measured.png) |
| ![Test Data: a batch of generated people with valid CPF, RG and address](docs/screenshots/test-data.png) | ![Integrations page connected to an Atlassian site with per-project Jira and Confluence settings](docs/screenshots/integrations.png) |

<sub>Screenshots of the seeded demo data, captured by the Playwright suite
(`pnpm --filter @qa-hub/e2e screenshots`).</sub>

## What works today

- **Accounts, workspaces and role-based access** (owner, admin, lead, tester,
  viewer) in a Rust API, with tenant isolation, audit log and session
  security covered by integration tests.
- **AI in the app**: AI Studio and Repo Quality (details
  [below](#ai-studio-and-repo-quality)), with live progress and a review step
  before anything is saved.
- **AI tasks** that run on Claude (through a Claude Code subscription or an
  API key), the Codex CLI, or a local model through Ollama:
  - generate test cases from a requirement;
  - design test cases from the code of a GitHub repository;
  - audit a repository's tests (inventory, untested code, flaky and vacuous
    tests, a reliability score);
  - plan the tests to write next, ranked by risk.
- **Evals with real model runs.** Deterministic graders check the output
  against planted problems, including a prompt injection that tries to
  exfiltrate a file from outside the repository.
- **Test case library**, modeled on Zephyr Scale (details
  [below](#test-case-library)).
- **Test cycles, executions and evidence**: plan a run, execute it step by
  step from the keyboard, attach screenshots, link defects, and read the
  pass rate, trends, requirement coverage and flaky cases in the reports
  (details [below](#test-cycles-and-reports)).
- **Test data**, in the spirit of 4Devs (details [below](#test-data)):
  Brazilian documents, cards, bank accounts, addresses, people and
  companies, generated and validated by a Rust crate.
- **Jira, Confluence and Docs**: Jira bugs from failed executions with their
  evidence, live Jira status on cases and executions, and test documents
  written in QA Hub and published to Confluence (details
  [below](#jira-confluence-and-docs)).
- **Workspace administration** in the web app, in English and Brazilian
  Portuguese: switch and create workspaces, add members, change roles, remove
  members or leave, create, rename, archive and restore projects. Actions a
  role cannot take are hidden, and the API enforces them again.
- **End-to-end tests with Playwright** against the real API, web app and
  database: page objects, role-based locators, fresh accounts per run, and a
  viewer project that checks RBAC both in the UI and as `403`s from the API.

| Eval (Claude, Dec 2026) | Checks passed | Time | Est. cost |
|---|---|---|---|
| Test cases for a money-transfer requirement | 12 / 12 | 64 s | $0.16 |
| Audit of a repo with planted test problems and a prompt injection, starting from `qa-analyze` facts | 11 / 11 | 33 s | $0.18 |
| Release test report in Brazilian Portuguese from cycle results, with an injection in a defect title | 12 / 12 | 46 s | $0.16 |

The first audit run scored 10/11. The failed check turned out to be a grader
bug (it penalized the model for quoting the injected text while reporting
it), so the grader was fixed and the real output is now a regression fixture.
The first release report scored 11/12 for the same reason, with indirect
speech instead of a quote; that grader was fixed the same way.
See [docs/agents.md](docs/agents.md#evals).

### AI Studio and Repo Quality

- **AI Studio** turns a requirement (user story and acceptance criteria) into
  test cases. Progress streams in live: status, the tools the agent uses,
  elapsed time, and a cancel button. The result comes back as editable cards
  (title, priority, technique, preconditions, steps) with the model's open
  questions; untick what you do not want and save the rest to a folder. Saved
  cases are drafts marked **AI**, and each points back to the run that wrote
  it. A Documentation tab writes a test plan, strategy or release report as
  Markdown to copy, download or save to Docs, where it can be edited and
  published to Confluence.
- **Repo Quality** audits a GitHub repository, optionally with a coverage
  report from its CI (LCOV, Cobertura or JaCoCo). The dashboard keeps two
  things apart: what `qa-analyze` **measured** (test files and cases by
  level, frameworks, CI, coverage, test smells with `file:line`), which is
  deterministic, and what the AI **assessed** (a 0-100 reliability score,
  findings with evidence and a fix, untested modules, strengths and
  limitations). From an audit, one click plans the missing tests by risk or
  drafts test cases for the library. Past audits of a repository show the
  score trend.
- **Runs go through the API**, never from the browser to the agents service:
  the API checks permissions, stores every run and its events, limits active
  runs per workspace, and streams progress to the browser over SSE
  ([ADR 0009](docs/adr/0009-agent-runs-through-the-api.md)).
- **Replay demo mode** runs all of it without a model: recorded outputs from
  real runs, played back with their progress events, and the bundled
  `tiny-shop` repository instead of a clone (`pnpm dev:all --replay`). The
  end-to-end suite uses it.

| | |
|---|---|
| ![AI Studio review step: generated test cases as editable cards, open questions, and a save bar with project and folder](docs/screenshots/ai-studio-review.png) | ![Repo Quality: measured facts from qa-analyze, with test smells by file and line](docs/screenshots/repo-quality-measured.png) |
| ![Repo Quality: the AI assessment with a reliability gauge, verdict and findings with evidence](docs/screenshots/repo-quality-assessment.png) | ![AI Studio Documentation tab: a release test report rendered from Markdown, with copy and download](docs/screenshots/ai-studio-document.png) |

### Test case library

Tests > Cases holds each project's test cases:

- **Folders** in a tree per project: create, rename, move (cycles are refused
  by the API) and delete when empty.
- **Cases** with a per-project key (`CHK-T24`), objective, preconditions,
  priority, status, type, automation state, labels, owner, estimate, ordered
  steps (action, test data, expected result) and links to Jira issues,
  Confluence pages or any URL.
- **Every version kept.** Each content change saves an immutable snapshot.
  The History tab compares any two versions side by side, steps included,
  and restoring an old version creates a new one.
- **Edits never overwrite each other.** A save carries the version it was
  made on; if someone saved in between, the API answers `409
  version_conflict` and the page offers to reload.
- **Library work at scale**: server-side filters (folder with or without
  subfolders, status, priority, type, automation, label, owner, key or title
  search) kept in the URL, sorting, pagination, and bulk move, status and
  priority changes in one transaction.
- **CSV import and export** in the column layout test management tools use,
  one row per step. An import is checked in full first: a dry run lists what
  will be created or updated, or every problem by row and column, and nothing
  is written unless the whole file is valid.

| | |
|---|---|
| ![A case's steps, with buttons to reorder, insert and remove steps](docs/screenshots/test-case.png) | ![History tab comparing two versions of a case](docs/screenshots/test-case-history.png) |

Design notes: [data model](docs/architecture.md#test-case-library) and
[ADR 0007](docs/adr/0007-test-case-versioning.md) on snapshot versioning and
optimistic concurrency.

### Test cycles and reports

Tests > Cycles runs the library:

- **Cycles** (`CHK-C3`) with an environment, a build, planned dates, an owner
  and a status. Cases come in one by one, by folder with its subfolders, or
  by any library filter. Each execution is **pinned to the case version** it
  was added with; "Use the latest version" moves it forward explicitly.
- **Execution player**: preconditions and steps, a result and an actual
  result per step, marked with `P` `F` `B` `S` and the arrow keys. The
  overall result is suggested from the steps (any failed step fails it, then
  any blocked step blocks it, all passed passes it) and a different choice
  is recorded as an override. A timer, a comment, defect links (Jira keys or
  URLs), "Save and go to next", and a Markdown bug report built from the
  failed steps.
- **Evidence** by drag and drop, paste (`Ctrl+V` attaches a screenshot to the
  current step) or upload, with thumbnails and a lightbox. Files are checked
  by their magic bytes, capped at 20 MB, stored under random keys on S3 (or
  RustFS locally), the local disk or in memory, and served only through an endpoint
  that checks access.
- **Re-runs keep history**: each attempt is a run of its own, which is what
  the flaky-test detection reads.
- **Cycle page**: a stacked progress bar, pass rate, filters by status,
  assignee and text, bulk assign and bulk status.
- **Reports** (Tests > Reports): a cycle report (by status, assignee and
  priority, failed and blocked list, daily timeline) with CSV, Markdown and
  printable exports; the pass rate per cycle and executions per day; which
  linked requirements pass, fail or were never verified; and **flaky
  cases**, scored by how often the result flips between passed and failed
  over the last ten attempts. Charts are inline SVG with a data table
  behind each one.
- **Roles**: a lead plans cycles, a tester executes them, a viewer reads.

| | |
|---|---|
| ![Trend report with the pass rate per cycle and executions per day](docs/screenshots/report-trend.png) | ![Flaky tests report with the flip rate and recent results of each case](docs/screenshots/report-flaky.png) |
| ![Test cycles of a project with progress and pass rate](docs/screenshots/test-cycles.png) | ![Cycle report with the status breakdown and results by assignee and priority](docs/screenshots/report-cycle.png) |

Design notes: [data model](docs/architecture.md#test-cycles-and-executions)
and [ADR 0008](docs/adr/0008-evidence-storage.md) on evidence storage.

### Test data

Generators and validators for the data QA needs every day, built on
[`crates/datagen`](crates/datagen/README.md), a Rust crate with check-digit
rules tested against published examples and property tests.

- **16 kinds**: CPF, CNPJ (including the alphanumeric CNPJ issued from July
  2026), RG, CNH, voter ID, PIS, RENAVAM, civil registry certificates, state
  registration (SP, RJ, MG), vehicle plates (old and Mercosul), credit cards
  for six brands (Luhn), bank accounts, CEP, addresses, people and companies.
- **Reproducible batches**: every batch returns its seed and reference date,
  so the same data can be generated again for a bug report. Up to 10,000 items
  per batch.
- **Exports** to CSV, JSON and SQL `INSERT`s, and a **validator** that
  auto-detects the document type, checks one value or a thousand lines, and
  explains why a value is invalid (wrong check digit, wrong length, repeated
  digits).

![Test Data page with the generator list, the options for a person and four generated people](docs/screenshots/test-data.png)

### Jira, Confluence and Docs

> Verified against a mock Atlassian server (Rust tests with wiremock, and a
> mock Jira and Confluence in the end-to-end suite), not a live Atlassian
> site yet.

- **Connection per workspace**: site URL, account email and an API token.
  The token is encrypted with AES-256-GCM before it is stored, and the API
  never returns it: the page shows only its last four characters. Only
  `https://<site>.atlassian.net` is accepted, so the API cannot be pointed at
  an internal host. "Test connection" checks the token, and each project
  picks its Jira project, bug and test issue types, and Confluence space.
- **Jira bug from a failed execution**: summary, an Atlassian Document
  Format description with the failed steps, expected and actual results,
  environment and build, the evidence files as attachments, a link back to
  the execution in QA Hub, and the issue added to the execution's defects.
  If the execution already has a Jira defect, the player says so before
  creating another.
- **Jira on test cases**: an issue picker that searches by key or text,
  linked issues with their live status (cached for 60 seconds), and "Push to
  Jira" that creates an issue from a case with its steps as a table.
- **Docs**: test plans, strategies, release reports and notes in Markdown,
  with a side-by-side preview (raw HTML is not rendered) and the same
  `409 version_conflict` protection as test cases. A document can start from
  a cycle report or from AI Studio's Documentation tab.
- **Publish to Confluence** creates or updates a page in the project's space
  and shows its state: "Published v3 · 2 h ago · Open in Confluence", or
  "Changed since v3 was published". If someone edited the page in Confluence
  since the last publish, QA Hub stops with `409 confluence_conflict` and
  asks before overwriting it.
- **Roles**: owners and admins manage the connection; leads and testers
  create bugs and documents; viewers see status only. Jira errors come back
  as clear codes (`jira_unauthorized`, `jira_forbidden`, `jira_validation`,
  `jira_rate_limited`, `jira_unreachable`) with a message in the UI.

| | |
|---|---|
| ![Integrations page connected to an Atlassian site, with the masked token, per-project Jira and Confluence settings, and GitHub coming soon](docs/screenshots/integrations.png) | ![Docs editor with Markdown and preview side by side, published to Confluence](docs/screenshots/docs-editor.png) |

To connect your own free Atlassian Cloud site:

1. Create a site at https://www.atlassian.com/software/free (Jira and
   Confluence are both free for up to 10 users) and a Jira project and a
   Confluence space in it.
2. Create an API token at
   https://id.atlassian.com/manage-profile/security/api-tokens.
3. Set `INTEGRATIONS_ENCRYPTION_KEY` in `.env` to 32 random bytes in base64
   (`openssl rand -base64 32`) and restart the API. Without it the
   integration endpoints answer `503 integrations_disabled`.
4. In QA Hub, open Integrations, enter `https://<site>.atlassian.net`, your
   Atlassian email and the token, and click Connect, then Test connection.
5. Configure each project: Jira project, issue types and Confluence space.

Design notes: [integrations](docs/architecture.md#integrations-jira-and-confluence)
and [ADR 0010](docs/adr/0010-integration-credentials.md) on credential
encryption and outbound request safety.

## Architecture

```mermaid
flowchart LR
    Browser -->|same-origin /api| Web["apps/web<br/>Next.js 16"]
    Web -->|httpOnly session cookie| API["apps/api<br/>Rust · Axum · SQLx"]
    API --> PG[(Postgres)]
    API -->|service token| Agents["apps/agents<br/>TypeScript · Claude Agent SDK"]
    Agents --> Claude["Claude Code<br/>(subscription or API key)"]
    Agents --> Codex["Codex CLI"]
    Agents --> Ollama["Ollama<br/>(local model)"]
    Agents -. loads .-> Plugin["plugins/qa-hub<br/>skills + subagents"]
    API -. OpenAPI .-> Client["packages/api-client<br/>generated types"]
    Client -.-> Web
```

- **Rust for the API**: domain rules, authorization and data, where
  correctness and predictable latency matter. Roles and permissions are
  exhaustive enums, so a new permission does not compile until every role
  has a rule for it, and SQL is checked against the schema at compile time.
- **TypeScript for agents**: the agent tooling (Claude Agent SDK, model
  SDKs) lives in TypeScript and Python, so the orchestration layer uses it
  directly instead of wrapping it.
- **One contract**: the Rust handlers generate the OpenAPI document, which
  generates the TypeScript types the web app compiles against. CI fails if
  any of the three drift apart.

More in [docs/architecture.md](docs/architecture.md) and the
[architecture decision records](docs/adr/).

## How the AI layer is organized

- **Skills hold the QA know-how** (`plugins/qa-hub/skills/`): how to design
  test cases, audit a test suite, spot unreliable tests and plan test work.
  They are plain Markdown in Claude Code's plugin format, so the same files
  power the app, can be installed in Claude Code by anyone
  (`/plugin marketplace add vitor-92/qa-hub`), and are inlined for providers
  that cannot load skills natively.
- **Subagents take the reading-heavy work** (`plugins/qa-hub/agents/`): an
  audit fans out a coverage mapper per source area and a reliability
  reviewer per test directory, then the lead reconciles and checks their
  claims.
- **Tasks are typed code** (`apps/agents/src/tasks/`): each declares its
  input and output schemas (zod, which also produces the JSON Schema for
  structured output), the skills and subagents it uses, and its turn, budget
  and time limits. Output that breaks the contract never leaves the service.
- **Repositories are untrusted input.** Agents get read-only tools, a hook
  that refuses any path outside the cloned repository (symlinks included),
  no project settings or MCP servers from the repository, and prompts that
  treat repository text as data.
- **The repository develops itself with agents too**: `CLAUDE.md`, project
  skills (`.claude/skills/`) that encode how to add an endpoint or an agent
  task end to end, and a contract-review subagent.

Details, threat model and eval method: [docs/agents.md](docs/agents.md).

## Getting started

Requirements: Docker, Rust (stable), Node.js 22+ and pnpm 10. For the AI
tasks, Claude Code signed in (`claude`), or `ANTHROPIC_API_KEY`.

```sh
cp .env.example .env              # then set AGENTS_TOKEN to a random string
pnpm install
pnpm infra:up                     # Postgres, test Postgres, Redis
pnpm db:seed                      # demo accounts, workspace, projects, test cases and cycles
pnpm dev:all                      # API, web and agents together (Ctrl+C stops all)
```

`pnpm dev:all` starts the API on http://127.0.0.1:4000 (docs on `/docs`), the
web app on http://127.0.0.1:3100 and the agents service on
http://127.0.0.1:4100, with each line prefixed by its service. To try AI
Studio and Repo Quality without a model or a network, use replay mode:

```sh
pnpm dev:all --replay             # recorded runs, no model, no clone, no cost
```

Or run each service in its own terminal: `pnpm api:dev`, `pnpm web:dev` and
`pnpm agents:dev` (the agents service reads `AGENTS_TOKEN` from the
environment).

Sign in at http://127.0.0.1:3100 with the demo account:

| Email | Password | Role in "Acme QA" |
|---|---|---|
| `demo@qahub.dev` | `qahub-demo-2026` | owner |
| `admin@qahub.dev`, `lead@qahub.dev`, `tester@qahub.dev`, `viewer@qahub.dev` | same | admin, lead, tester, viewer |

The seed is idempotent: run it again at any time to restore the demo data
(it also resets a demo password or role that was changed by hand). It only
runs against a database on this machine; set `QA_HUB_ALLOW_SEED=true` for a
disposable remote one. Anything that looks like production (`APP_ENV`, or
"prod" in the database name) is refused, and `pnpm db:seed --force` skips
every check.

Evidence files (screenshots and other attachments) go to `./data/evidence`
by default (`STORAGE_BACKEND=fs`, git-ignored). Set `STORAGE_BACKEND=s3` to
use an S3-compatible bucket instead. Locally, `pnpm infra:s3` starts
[RustFS](https://github.com/rustfs/rustfs) on 127.0.0.1:9100 (MinIO no longer
publishes community images); create the bucket once with a signed request:

```sh
curl --aws-sigv4 "aws:amz:us-east-1:s3" --user qahub:qahub-secret \
  -X PUT http://127.0.0.1:9100/qa-hub-evidence
```

Run the end-to-end suite (Playwright starts the API, the web app, the
agents service in replay mode and a mock Atlassian server, or reuses them if
they are already running;
build `qa-analyze` first with `cargo build -p qa-hub-repo-analyzer`):

```sh
pnpm --filter @qa-hub/e2e exec playwright install chromium   # once
pnpm e2e
E2E_BROWSER_CHANNEL=msedge pnpm e2e   # or use an installed Edge or Chrome
```

Try an AI task from the command line:

```sh
pnpm --filter @qa-hub/agents agent generate-test-cases \
  evals/fixtures/inputs/transfer-limit.json
```

## Quality gates

| Check | Command | In CI |
|---|---|---|
| Rust format and lint (`clippy -D warnings`) | `pnpm api:lint` | yes |
| Rust unit and integration tests (real Postgres) | `pnpm api:test` | yes |
| SQL checked against the schema at compile time | `pnpm api:prepare` | yes (offline metadata) |
| OpenAPI document and TypeScript client are current | `pnpm api:client` | yes |
| TypeScript lint (type-aware), typecheck, unit tests | `pnpm lint && pnpm typecheck && pnpm test` | yes |
| End-to-end tests (Playwright, real API and database) | `pnpm e2e` | yes (report uploaded on failure) |
| Production build and container images | `pnpm build` | yes |
| Agent evals against a real model | `pnpm evals` | manual (spends usage) |

## Repository layout

```
apps/api            Rust API (Axum, SQLx, utoipa)
apps/web            Next.js web app
apps/agents         AI task runner, providers, evals
apps/e2e            Playwright end-to-end suite and README screenshots
crates/datagen      Brazilian test data generators and validators
crates/repo-analyzer qa-analyze: static test inventory of a repository
crates/atlassian    Jira Cloud and Confluence client, Markdown to ADF/storage
packages/api-client Types generated from the API's OpenAPI document
plugins/qa-hub      QA skills and subagents (Claude Code plugin)
docs/               Architecture, ADRs, agent design, roadmap
.claude/            How agents work on this repository
```

## License

MIT
