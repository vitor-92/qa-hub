# Architecture

## Components

| Component | Responsibility | Talks to |
|---|---|---|
| `apps/web` (Next.js) | UI, server-side rendering, i18n. Holds no business rules. | API, through a same-origin `/api` rewrite |
| `apps/api` (Rust) | Identity, sessions, workspaces, RBAC, audit log, the test case library, test cycles, executions, evidence and reports, agent runs, documents, and the Jira and Confluence integrations. The only component that writes the database and the evidence store. | Postgres, evidence storage, agents service, Jira/Confluence/GitHub |
| `apps/agents` (TypeScript) | Runs AI tasks with a chosen provider; validates input and output. Stateless apart from in-flight runs. | Claude Code, Codex CLI, Ollama |
| `plugins/qa-hub` | QA skills and subagents shared by every provider and installable in Claude Code. | loaded by the agents service |
| Postgres | System of record. | |
| Redis | Job queue for integration syncs (next phase). Agent runs do not need it: see [Agent runs](#agent-runs). | |
| Evidence storage | Execution evidence such as screenshots: an S3-compatible bucket (RustFS locally), a folder on disk, or memory in tests. See [Evidence storage](#evidence-storage). | |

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
`ManageCycles`, `RunAgents`, `ManageProjects`, `ManageIntegrations`,
`ManageMembers`, `ManageWorkspace`). The mapping is one exhaustive `match` in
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
  immutable. Test executions reference `(case_id, version)`, so a result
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

## Test cycles and executions

Cycles live under a project too: `/v1/workspaces/{w}/projects/{p}/cycles`,
`/executions`, `/reports`, and the workspace `/dashboard`. Permissions:

| Action | Permission | Roles |
|---|---|---|
| Read cycles, executions, evidence and reports | `Read` | everyone |
| Record step results and overall results, re-run, upload or delete evidence, link defects | `ExecuteTests` | tester and up |
| Create, edit, archive cycles; add, remove, refresh executions; assign | `ManageCycles` | lead and up |

`ManageCycles` is separate from `WriteTests` because a tester edits cases in
the library but does not plan the team's runs. An archived cycle is
read-only (`409 conflict`).

```mermaid
erDiagram
    projects ||--|| test_cycle_counters : "numbers cycles with"
    projects ||--o{ test_cycles : "has"
    test_cycles ||--o{ test_executions : "runs"
    test_cases ||--o{ test_executions : "is run as"
    test_case_versions ||--o{ test_executions : "pinned version"
    test_executions ||--|{ test_execution_runs : "attempts"
    test_execution_runs ||--o{ test_step_results : "per step"
    test_executions ||--o{ test_execution_defects : "links"
    test_executions ||--o{ evidence_files : "has"
    test_execution_runs ||--o{ evidence_files : "attached during"
    workspaces ||--o{ evidence_files : "owns"

    test_cycles {
        uuid id PK
        uuid project_id FK
        text key "CHK-C3"
        text name
        enum status "planned, in_progress, done"
        text environment
        text build
        date planned_start
        date planned_end
        uuid owner_id FK
        timestamptz archived_at
    }
    test_executions {
        uuid id PK
        uuid cycle_id FK "unique with case_id"
        uuid case_id FK
        int case_version FK "pinned"
        int position
        uuid assignee_id FK
        enum status "mirrors the latest run"
        int attempts
        uuid executed_by FK
        timestamptz executed_at
    }
    test_execution_runs {
        uuid id PK
        uuid execution_id FK
        int attempt "unique per execution"
        int case_version "version this attempt ran"
        enum status "never not_run"
        enum suggested_status "from the steps"
        bool status_overridden
        text comment
        int duration_seconds
        timestamptz executed_at
    }
    test_step_results {
        uuid run_id PK
        int position PK
        enum status "not_run, passed, failed, blocked, skipped"
        text actual_result
    }
    test_execution_defects {
        uuid execution_id FK
        int position
        enum kind "jira_issue, url, confluence_page"
        text ref "Jira key, uppercased"
        text title
    }
    evidence_files {
        uuid id PK
        uuid workspace_id FK
        uuid execution_id FK
        uuid run_id FK
        int step_position "null for the whole execution"
        text object_key "random, unique"
        text filename "sanitized"
        text content_type "sniffed"
        bigint size_bytes
        text sha256
    }
```

- **Keys.** `CHK-C3` comes from `test_cycle_counters`, allocated the same way
  as case keys.
- **Pinned versions.** Adding a case to a cycle records its current version,
  and the player shows that snapshot, not the live case. "Use the latest
  version" re-pins an execution; an attempt that already has a final result
  keeps the version it ran, while an open attempt is re-pinned and its step
  results are cleared, since they described other steps.
- **Runs are the history.** Every attempt is a row in `test_execution_runs`;
  the execution row mirrors the latest one for fast lists and filters. A
  re-run is allowed once the latest attempt is final, and starts attempt
  `n + 1`. The flaky detection reads these rows.
- **Suggested result.** `domain::execution::suggest_status`: any failed step
  makes the attempt failed, otherwise any blocked step makes it blocked,
  all steps passed makes it passed, and otherwise there is no suggestion.
  A result that differs from the suggestion is stored with
  `status_overridden = true`.
- **Cycle status** is set by people, with one automatic step: the first
  recorded result moves a planned cycle to in progress.
- **Pass rate** is passed ÷ (passed + failed + blocked), over the latest
  attempt of each execution. Skipped executions count towards progress but
  not towards the pass rate.
- **Flaky cases.** `domain::reports::flaky_score` looks at the last 10 passed
  or failed attempts of a case across cycles (blocked and skipped say
  nothing about the test). The flip rate is the share of consecutive pairs
  whose result changed. A case with at least 4 such attempts and a flip
  rate of 0.4 or more is flaky. The function is pure and unit-tested.
- **Coverage.** A requirement is a Jira issue or a page linked from cases.
  It fails when the latest result of any covering case failed or was
  blocked, passes when all of them passed, and is "not verified" otherwise.
- **Audit.** Every change writes an audit entry in the same transaction. The
  dashboard's recent activity reads the audit log, leaving out per-step
  entries, which would drown everything else.
- **Exports.** The cycle report exports as CSV (formula cells escaped, as for
  the library), Markdown and a self-contained printable HTML page served
  with a CSP that allows nothing but its inline styles.

### Evidence storage

See [ADR 0008](adr/0008-evidence-storage.md). The API owns a `Storage` trait
(`put`, `get`, `delete`) with three backends chosen by `STORAGE_BACKEND`:

| Backend | Use | Settings |
|---|---|---|
| `s3` | RustFS locally, AWS S3 or any S3-compatible store, through `object_store` | `S3_ENDPOINT`, `S3_BUCKET`, `S3_REGION`, `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY` (default to `MINIO_ROOT_USER`/`MINIO_ROOT_PASSWORD`) |
| `fs` (default) | one machine, no extra service | `STORAGE_FS_DIR`, default `./data/evidence`, git-ignored |
| `memory` | integration tests | none |

An upload is a multipart request capped at `EVIDENCE_MAX_BYTES` (20 MiB by
default). The type comes from the file's first bytes, never from the
client: PNG, JPEG, GIF, WebP, PDF, MP4, WebM, zip, JSON and UTF-8 text are
accepted, anything else gets `415`. The object key is random and starts
with `workspaces/{workspace_id}/evidence/`; the row stores the sanitized
file name, size and SHA-256. The object is written before the row is
inserted, and deleted after the deleting transaction commits, so a failure
leaves at worst an orphaned object, never a row without its file.

Downloads go through `GET .../evidence/{id}`, which checks `Read` on the
workspace like any other route. Images are sent `inline` (thumbnails), the
rest as `attachment`, always with `X-Content-Type-Options: nosniff`, a
`Content-Security-Policy` of `default-src 'none'` plus `sandbox`, and
`Cross-Origin-Resource-Policy: same-origin`.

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

## Integrations: Jira and Confluence

A workspace connects one Atlassian Cloud site. The API calls it through
`crates/atlassian` (Jira REST v3, Confluence v2 and the Markdown-to-ADF and
Markdown-to-storage converters). The browser never talks to Atlassian.

```mermaid
flowchart LR
    Web["apps/web"] -->|/api, session cookie| API["apps/api"]
    API -->|decrypt token per call| Keyring["Keyring<br/>INTEGRATIONS_ENCRYPTION_KEY"]
    API -->|Basic e-mail + token, https| Site["your-site.atlassian.net"]
    API --> PG[(Postgres<br/>ciphertext only)]
```

### Credentials

See [ADR 0010](adr/0010-integration-credentials.md).
`integration_connections` holds:

- the site URL, the account e-mail and display name;
- the API token encrypted with AES-256-GCM, plus its key version;
- a four-character hint, and the status of the last check.

The associated data binds each ciphertext to its connection and workspace.
Responses show `•••• 9f3a`, never the token. Without
`INTEGRATIONS_ENCRYPTION_KEY`, the integration routes answer
`503 integrations_disabled` and the rest of the app works as before.

Site URLs must be `https://<name>.atlassian.net`, and the check runs on
connect and again on every use. `INTEGRATIONS_ALLOW_INSECURE_BASE_URL=true`
lifts the check for the wiremock tests and the end-to-end mock only. It is
off by default, the API logs a warning at startup when it is on, and the
Integrations page shows a "test mode" badge.

### Per-project settings

`project_integration_settings` maps a QA Hub project to:

- a Jira project key;
- a bug issue type and a test case issue type, stored as id and name;
- a Confluence space (id and key) and an optional parent page.

The Integrations page fills its dropdowns from the site, using `project/search`,
`createmeta/{key}/issuetypes` without sub-tasks, and `spaces`. A project is
"ready" for bugs, test cases or docs once the matching settings are present.

### Jira

| Action | Route | Permission |
|---|---|---|
| File a bug from an execution | `POST .../projects/{p}/executions/{e}/jira-bug` | `execute_tests` |
| Link an issue to a case (picker) | `GET .../integrations/jira/search?q=`, `POST .../cases/{c}/jira-links` | `write_tests` |
| Push a case as an issue | `POST .../cases/{c}/jira-issue` | `write_tests` |
| Live status of keys | `GET .../integrations/jira/issues?keys=` | `read` |

- **Bugs from executions.**
  - The description is the execution's bug report as ADF: steps, expected
    and actual results, test data, environment, and links back to QA Hub.
    It uses the absolute `PUBLIC_WEB_URL`.
  - Evidence from that attempt is attached, capped by
    `JIRA_ATTACHMENT_MAX_BYTES` and 10 files. A web link points back to the
    execution.
  - The new key is appended to the execution's defects, and the issue is
    recorded in `jira_issues_created`. A second bug for the same attempt
    answers `409 jira_bug_exists` unless the request has `force`.
  - A failed upload or remote link becomes a warning in the response. The
    issue already exists, so the call doesn't fail for it.
- **The picker.**
  - The search runs `project = "PAY" AND (summary ~ "…" OR key = "…")`.
    Quotes and backslashes are escaped, and control characters and Lucene
    operators are turned into spaces, so typed text can't change the
    query.
  - Linking checks that the issue exists, then saves a new case version with
    the link.
- **Pushing a case** creates an issue of the test type, with the steps as an
  ADF table and a link back, and links it on the case.
- **Statuses** are cached in process for 60 seconds per workspace and key,
  for up to 5,000 entries. "Not found" is cached too. Chips are colored by
  Jira's status category (to do, in progress, done), and the status name is
  always written out.

### Docs and Confluence

`documents` holds Markdown with a title, a kind (test plan, test strategy,
release test report, other), an optional project and a version.

- **Optimistic concurrency.** A save sends the version it started from.
  A stale save answers `409 version_conflict`, and so does a save racing
  another one.
- **Sources.** Documents come from three places:
  - written in Docs;
  - created from a cycle report (`from-cycle-report`, the same Markdown as
    the report's export);
  - created from Markdown (`from-markdown`), which AI Studio's "Save to Docs"
    uses, recording the agent run in `source_meta`.
- **Publishing** (`POST .../documents/{id}/publish`, `write_tests`) converts
  the Markdown to Confluence storage format and creates a page under the
  project's space and parent page, or updates the page it created before.
  - QA Hub keeps the page version it last published. If Confluence's
    version is newer, someone edited the page there, and the API answers
    `409 confluence_conflict` instead of overwriting it.
  - `force: true` overwrites.
  - A page deleted in Confluence is created again.
  - A failure is stored as `last_sync_error` and shown in the editor.
- **The editor's preview** renders with `react-markdown` and `remark-gfm`.
  Raw HTML is skipped and links open with `noopener`, so a document can't
  inject markup into the app.

### Errors

Failures from Atlassian keep a stable code and a message without secrets:

| Code | HTTP |
|---|---|
| `jira_unauthorized` / `confluence_unauthorized` | 502 |
| `jira_forbidden` / `confluence_forbidden` | 502 |
| `jira_not_found` / `confluence_not_found` | 404 |
| `jira_validation` / `confluence_validation`, with field messages | 422 |
| `jira_rate_limited` / `confluence_rate_limited` | 429 |
| `jira_unreachable` / `confluence_unreachable` (timeouts, 5xx, bad JSON) | 502 |

A 401 from Atlassian also marks the connection as failing, so the
Integrations page shows the problem before the next person runs into it.

## Local infrastructure notes

- `postgres-test` is a separate container tuned for throwaway databases (no
  fsync, minimal WAL). Its data stays on disk on purpose: an earlier tmpfs
  setup grew with every test database and was killed by the Docker VM's
  out-of-memory killer, which showed up as connection resets.
- Local URLs use `127.0.0.1`. On Windows, `localhost` resolves to IPv6 first
  and each new connection to a Docker port pays a ~2 second fallback (measured), which
  dominated the integration test run.
