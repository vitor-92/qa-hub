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

> Status: foundation and AI layer are in place (see [what works today](#what-works-today)).
> Test management, test data and the Atlassian integrations are next; see the
> [roadmap](docs/roadmap.md).

| | |
|---|---|
| ![Dashboard of the seeded "Acme QA" workspace](docs/screenshots/dashboard.png) | ![Members settings with a role picker per member](docs/screenshots/members.png) |
| ![Projects settings with the create form and active projects](docs/screenshots/projects.png) | ![Sign-in page](docs/screenshots/login.png) |

<sub>Screenshots of the seeded demo data, captured by the Playwright suite
(`pnpm --filter @qa-hub/e2e screenshots`).</sub>

## What works today

- **Accounts, workspaces and role-based access** (owner, admin, lead, tester,
  viewer) in a Rust API, with tenant isolation, audit log and session
  security covered by integration tests.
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
pnpm infra:up                     # Postgres, test Postgres, Redis, MinIO
pnpm db:seed                      # demo accounts, workspace and projects
pnpm api:dev                      # API on http://127.0.0.1:4000, docs on /docs
pnpm web:dev                      # web on http://127.0.0.1:3100
pnpm agents:dev                   # agents on http://127.0.0.1:4100
```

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

Run the end-to-end suite (Playwright starts the API and the web app, or
reuses them if they are already running):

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
packages/api-client Types generated from the API's OpenAPI document
plugins/qa-hub      QA skills and subagents (Claude Code plugin)
docs/               Architecture, ADRs, agent design, roadmap
.claude/            How agents work on this repository
```

## License

MIT
