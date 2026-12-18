# Architecture

## Components

| Component | Responsibility | Talks to |
|---|---|---|
| `apps/web` (Next.js) | UI, server-side rendering, i18n. Holds no business rules. | API, through a same-origin `/api` rewrite |
| `apps/api` (Rust) | Identity, sessions, workspaces, RBAC, audit log, and soon test management and integrations. The only component that writes the database. | Postgres, agents service, Jira/Confluence/GitHub |
| `apps/agents` (TypeScript) | Runs AI tasks with a chosen provider; validates input and output. Stateless apart from in-flight runs. | Claude Code, Codex CLI, Ollama |
| `plugins/qa-hub` | QA skills and subagents shared by every provider and installable in Claude Code. | loaded by the agents service |
| Postgres | System of record. | |
| Redis | Job queue for agent runs and integration syncs (next phase). | |
| MinIO | S3-compatible storage for execution evidence such as screenshots (next phase). | |

## Request path

1. The browser only ever talks to the web origin. `/api/*` is rewritten to the
   Rust API, so the session cookie is first-party and no CORS is involved.
2. The API authenticates the session cookie (an opaque 256-bit token; only
   its SHA-256 is stored), then each handler asks
   `user.authorize(workspace_id, Permission::X)`.
3. For AI work, the API will check `Permission::RunAgents`, create a run row,
   and call the agents service with a shared service token. The agents
   service streams progress over server-sent events and returns
   schema-validated output, which the API persists.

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

## Local infrastructure notes

- `postgres-test` is a separate container tuned for throwaway databases (no
  fsync, minimal WAL). Its data stays on disk on purpose: an earlier tmpfs
  setup grew with every test database and was killed by the Docker VM's
  out-of-memory killer, which showed up as connection resets.
- Local URLs use `127.0.0.1`. On Windows, `localhost` resolves to IPv6 first
  and each new connection to a Docker port pays a ~2 second fallback (measured), which
  dominated the integration test run.
