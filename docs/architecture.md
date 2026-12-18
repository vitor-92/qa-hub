# Architecture

## Components

| Component | Responsibility | Talks to |
|---|---|---|
| `apps/web` (Next.js) | UI, server-side rendering, i18n. Holds no business rules. | API, through a same-origin `/api` rewrite |
| `apps/api` (Rust) | Identity, sessions, workspaces, RBAC, audit log, the test case library, agent runs, and soon test execution and integrations. The only component that writes the database. | Postgres, agents service, Jira/Confluence/GitHub |
| `apps/agents` (TypeScript) | Runs AI tasks with a chosen provider; validates input and output. Stateless apart from in-flight runs. | Claude Code, Codex CLI, Ollama |
| `plugins/qa-hub` | QA skills and subagents shared by every provider and installable in Claude Code. | loaded by the agents service |
| Postgres | System of record. | |
| Redis | Job queue for integration syncs (next phase). Agent runs do not need it: see [Agent runs](#agent-runs). | |
| MinIO | S3-compatible storage for execution evidence such as screenshots (next phase). | |

## Request path

1. The browser only ever talks to the web origin. `/api/*` is rewritten to the
   Rust API, so the session cookie is first-party and no CORS is involved.
2. The API authenticates the session cookie (an opaque 256-bit token; only
   its SHA-256 is stored), then each handler asks
   `user.authorize(workspace_id, Permission::X)`.
3. For AI work, the API checks `Permission::RunAgents`, creates a run row
   and calls the agents service with a shared service token. The agents
   service streams progress over server-sent events and returns
   schema-validated output, which the API persists and streams on to the
   browser. See [Agent runs](#agent-runs).

## Authorization model

Roles are per workspace: owner, admin, lead, tester, viewer. Handlers never
check roles; they ask for a permission (`Read`, `ExecuteTests`, `WriteTests`,
`RunAgents`, `ManageProjects`, `ManageIntegrations`, `ManageMembers`,
`ManageWorkspace`). The mapping is one exhaustive `match` in
`apps/api/src/domain/role.rs`, with tests asserting the ladder property (each
role can do everything the role below it can).

Rules enforced in the API and covered by integration tests:

- non-members receive 404 for a workspace, so its existence is not revealed;
- nobody grants a role above their own; only owners create, demote or remove
  owners;
- a workspace always keeps at least one owner (`409 last_owner`); owner rows
  are locked while a membership change is checked, so concurrent demotions
  cannot both succeed;
- any member may leave a workspace without a permission, except the last
  owner;
- every change to workspace data writes an audit entry in the same
  transaction.

Clients do not mirror this matrix. `GET /v1/workspaces/{id}` returns the
caller's role, the permissions it grants and the roles the caller may hand
out, and the web app shows or hides actions from those lists.

## Contract between Rust and TypeScript

```
#[utoipa::path] handlers  ->  openapi.json  ->  schema.d.ts  ->  web app types
      (apps/api)             (export-openapi)   (openapi-typescript)
```

`pnpm api:client` regenerates both files. CI regenerates them and fails on any
difference, and an integration test asserts that every route is documented
and declares the right security. A field renamed in Rust therefore breaks the
web app's typecheck, not production.

## Data access

SQLx with `query!` macros: every statement is checked against the real schema
at compile time. The query metadata is committed in `.sqlx/`, so builds and CI
compile offline without a database. Integration tests use `#[sqlx::test]`,
which creates a fresh database per test from the migrations, so tests run in
parallel without sharing state.

## Test case library

The library lives under a project: `/v1/workspaces/{w}/projects/{p}/folders`
and `/cases`. Reading needs `Read`, every change `WriteTests`; a project of
another workspace answers 404 like a workspace the caller is not in, and an
archived project's library is read-only (`409 project_archived`).

```mermaid
erDiagram
    projects ||--o{ test_folders : "has"
    projects ||--|| test_case_counters : "numbers cases with"
    projects ||--o{ test_cases : "has"
    test_folders ||--o{ test_folders : "parent of"
    test_folders |o--o{ test_cases : "files"
    test_cases ||--o{ test_case_steps : "ordered steps"
    test_cases ||--o{ test_case_links : "links"
    test_cases ||--|{ test_case_versions : "history"
    users |o--o{ test_cases : "owns, created, updated"
    users |o--o{ test_case_versions : "authored"

    test_folders {
        uuid id PK
        uuid project_id FK
        uuid parent_id FK "null at the top level"
        text name "unique among siblings, no slash"
        int position
    }
    test_case_counters {
        uuid project_id PK
        int next_number
    }
    test_cases {
        uuid id PK
        uuid project_id FK
        int number "unique per project"
        text key "CHK-T24"
        uuid folder_id FK "null at the project root"
        text title
        text objective
        text preconditions
        enum priority "critical, high, medium, low"
        enum status "draft, ready, deprecated"
        enum type
        enum automation "manual, automated, to_automate"
        text_array labels "GIN index"
        int estimated_minutes
        uuid owner_id FK
        enum source "manual, ai, import"
        jsonb source_meta
        int version "current version"
        timestamptz archived_at
    }
    test_case_steps {
        uuid case_id FK
        int position
        text action
        text test_data
        text expected_result
    }
    test_case_links {
        uuid case_id FK
        int position
        enum kind "jira_issue, url, confluence_page"
        text ref
        text title
    }
    test_case_versions {
        uuid case_id PK
        int version PK
        jsonb snapshot "fields, steps and links"
        enum change "created, edited, restored, imported, bulk_edited"
        int restored_from
        uuid author_id FK
    }
```

- **Keys.** `CHK-T24` is allocated from `test_case_counters` with
  `insert ... on conflict do update set next_number = next_number + n
  returning`, which takes a row lock for the rest of the transaction.
  Concurrent creates queue on that row instead of racing on `max(number) + 1`;
  an integration test fires 20 creates at once and expects 20 distinct keys.
  Keys are never reused, even after a case is archived.
- **Folders.** The parent reference is a composite foreign key
  `(project_id, parent_id)`, so a folder cannot point into another project.
  Moves take a transaction-scoped advisory lock per project and check with a
  recursive query that the new parent is not the folder or one of its
  descendants; two concurrent moves cannot build a cycle between them. A
  folder is deleted only when its subtree holds no case, archived ones
  included.
- **Versions.** See [ADR 0007](adr/0007-test-case-versioning.md). The row in
  `test_cases` is the current state, kept for querying; each content change
  also writes a full snapshot to `test_case_versions`, which a trigger makes
  immutable. Test executions will reference `(case_id, version)`, so a result
  always points at the exact steps that were run.
- **Filters** run in SQL: folder subtree by recursive query, enums with
  `= any(...)`, labels with the array overlap operator on the GIN index, and
  key or title search with an escaped `ILIKE` (no `pg_trgm`, which would need
  an extension the app role may not be allowed to create).
- **CSV.** Parsing and writing live in `domain/case_csv.rs`, apart from HTTP
  and SQL, and are unit-tested. An import parses and validates the whole file,
  plans the folders it needs, and writes inside one transaction only when
  there is no error. Cells starting with `=`, `+`, `-` or `@` are prefixed
  with `'` on export so spreadsheets do not run them as formulas. Uploads are
  capped at 2 MiB and must be sent as `text/csv`.

## Agent runs

The browser never talks to the agents service; every run goes through the
API, which owns permissions, persistence and the audit log
([ADR 0009](adr/0009-agent-runs-through-the-api.md)).

```mermaid
sequenceDiagram
    autonumber
    participant B as Browser
    participant W as Web (Next.js)
    participant A as API (Rust)
    participant DB as Postgres
    participant G as Agents service

    B->>W: POST /api/v1/workspaces/{id}/agent-runs
    W->>A: same request (rewrite, session cookie)
    A->>A: RunAgents permission, task allowlist, input checks
    A->>DB: lock workspace, count active runs (429 over the limit)
    A->>DB: insert run (queued)
    A->>G: POST /v1/runs (service token)
    G-->>A: 202 {id}
    A->>DB: running, remote id, audit agent_run.started
    A-->>B: 201 AgentRun
    A-)G: follower task: GET /v1/runs/{id}/events (SSE)
    B->>W: EventSource /api/.../agent-runs/{id}/events
    W->>A: proxied, not buffered
    A->>DB: stored events after Last-Event-ID
    A-->>B: progress events (replay)
    loop while the run is active
        G--)A: progress
        A->>DB: insert event (run_id, seq)
        A--)B: progress (live, via an in-memory hub)
    end
    G--)A: done
    A->>G: GET /v1/runs/{id} (output, usage, static analysis)
    A->>DB: succeeded or failed, output, usage
    A--)B: done (run summary), stream closes
```

- **Persistence.** `agent_runs` holds the input, status, output, static
  analysis facts, usage and error of every run; `agent_run_events` holds its
  progress events keyed by `(run_id, seq)`, so a repeated event from a
  reconnect is written once. Finishing is conditional on the run still being
  queued or running, so the first terminal state wins: a cancel that races
  a success cannot flip it.
- **Following.** One tokio task per active run reads the agents service's
  SSE stream, writes each event and publishes it on an in-memory broadcast
  hub. A dropped stream is retried with backoff (8 attempts); the agents
  service replays a run's events from the start, and the `seq` key drops the
  duplicates. After the last attempt the run fails as `agents_unreachable`.
- **Browser stream.** `GET .../agent-runs/{id}/events` subscribes to the hub
  first, then sends the stored events after `Last-Event-ID`, so nothing falls
  in the gap between the two. It sends `done` with the run summary and
  closes when the run ends; a finished run replays its events and closes at
  once. A keep-alive comment goes out every 15 s, and the response carries
  `Cache-Control: no-transform` and `X-Accel-Buffering: no` so neither the
  Next.js rewrite nor a proxy buffers or compresses it. If the stream cannot
  be kept open, the web app polls the run instead.
- **Restarts.** On start, the API looks for runs left queued or running. Those
  with a remote id are followed again (the agents service still has them in
  memory); those the agents service no longer knows, or that never got a
  remote id, fail as `interrupted`. This assumes a single API instance;
  several instances would need a lease per run.
- **Limits.** At most `AGENT_RUNS_PER_WORKSPACE` (default 3) active runs per
  workspace, checked under a transaction-scoped advisory lock on the
  workspace so two concurrent starts cannot both pass.
- **Saving cases.** `POST .../projects/{project_id}/agent-runs/{id}/save-cases`
  turns selected generated cases, with the reviewer's edits, into draft test
  cases in one transaction, through the same functions the case library
  uses. Each gets `source = ai` and `source_meta` naming the run, task,
  provider, model and index, and a first version like any other case.
- **Untrusted output.** Everything a model wrote is rendered as text. The
  test document's Markdown goes through `react-markdown` with raw HTML
  skipped and its URL filter on (no `javascript:` links); images show their
  alt text instead of loading a remote URL.

## Local infrastructure notes

- `postgres-test` is a separate container tuned for throwaway databases (no
  fsync, minimal WAL). Its data stays on disk on purpose: an earlier tmpfs
  setup grew with every test database and was killed by the Docker VM's
  out-of-memory killer, which showed up as connection resets.
- Local URLs use `127.0.0.1`. On Windows, `localhost` resolves to IPv6 first
  and each new connection to a Docker port pays a ~2 second fallback (measured), which
  dominated the integration test run.
