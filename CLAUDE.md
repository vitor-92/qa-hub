# QA Hub

A hub for QA engineers: AI-assisted test design and repository quality
analysis, test management (cases, cycles, executions with evidence), test
data generation, and integrations with Jira, Confluence and GitHub.

## Layout

| Path | What | Stack |
|---|---|---|
| `apps/api` | HTTP API: auth, RBAC, domain, integrations | Rust, Axum, SQLx, Postgres |
| `apps/web` | Web app | Next.js 16, React 19, Tailwind 4, next-intl |
| `apps/agents` | AI task runner and its internal HTTP API | TypeScript, Claude Agent SDK, Hono, zod |
| `apps/e2e` | End-to-end suite and README screenshots | Playwright, TypeScript |
| `packages/api-client` | TypeScript types generated from the API's OpenAPI document | openapi-typescript |
| `crates/datagen` | Brazilian test data generators and validators | Rust |
| `crates/repo-analyzer` | `qa-analyze`: static test inventory the audit agents start from | Rust |
| `crates/atlassian` | Jira Cloud v3 / Confluence v2 client, Markdown to ADF and storage | Rust, reqwest |
| `plugins/qa-hub` | QA skills and subagents, in Claude Code plugin format | Markdown |
| `docs/` | Architecture, ADRs, agent design | |

## Commands

```sh
pnpm install
pnpm infra:up            # Postgres (dev + test), Redis, MinIO in Docker
pnpm db:seed             # idempotent demo data; demo@qahub.dev / qahub-demo-2026
pnpm api:dev             # API on :4000, docs on /docs
pnpm --filter @qa-hub/web dev     # web on :3100
pnpm --filter @qa-hub/agents dev  # agents on :4100 (needs AGENTS_TOKEN)

pnpm api:test            # Rust unit + integration tests (needs postgres-test)
pnpm api:lint            # rustfmt + clippy -D warnings
pnpm lint && pnpm typecheck && pnpm test   # all TypeScript packages
pnpm e2e                 # Playwright; starts or reuses API + web. Not in `pnpm test`
                         # E2E_BROWSER_CHANNEL=msedge to use Edge instead of bundled Chromium
pnpm --filter @qa-hub/e2e screenshots      # README screenshots; needs db:seed
pnpm --filter @qa-hub/agents evals         # real model calls; spends usage
```

## Rules that are easy to break

- The API contract flows one way: Rust handlers with `#[utoipa::path]` ->
  `pnpm api:client` -> `packages/api-client` -> web. Never hand-edit
  `openapi.json` or `schema.d.ts`; CI fails when they are stale.
- SQL is checked at compile time against `.sqlx/`. After changing a query or
  a migration, run `pnpm api:prepare` and commit `.sqlx/`.
- Migrations are append-only. Never edit one that has been committed.
- Handlers ask for a `Permission`, never a role. The role matrix lives only in
  `apps/api/src/domain/role.rs`.
- A non-member gets 404 for a workspace, not 403.
- Membership changes go through `domain::membership::check`; the web only
  hides actions using the `permissions` and `grantable_roles` that
  `GET /v1/workspaces/{id}` returns, it never re-implements the role matrix.
- Use `127.0.0.1`, not `localhost`, in local URLs (Windows IPv6 fallback adds
  ~2 s per connection).
- The web app talks to the API only through `apps/web/src/lib/api/`; ESLint
  blocks `fetch` elsewhere.
- Every user-facing string in the web app goes through `messages/en.json`
  and `messages/pt-BR.json`.
- E2E tests use role and label locators scoped to `main` (Next adds its own
  `role=alert`/`status` elements outside it), create their own data through
  the API, and never depend on the seed.
- Agent tasks treat repositories and requirements as untrusted data. Keep new
  tools read-only and keep the workspace guard on any tool that takes a path.
  See `docs/agents.md`.

## Language

Code, comments, commits and docs are in English. The UI ships in English and
Brazilian Portuguese.
