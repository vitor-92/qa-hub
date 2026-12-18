---
name: add-api-endpoint
description: Add or change an endpoint in the QA Hub Rust API (apps/api), end to end through the generated TypeScript client. Use when asked to add a route, resource, migration or field to the API.
---

# Add an API endpoint

The API is the source of truth for the contract, so a change is done only
when it has flowed all the way to the TypeScript client.

1. Schema. If the endpoint needs new tables or columns, add a new file in
   `apps/api/migrations/` named `NNNN_description.sql`, next number in
   sequence. Never edit a committed migration. Name constraints explicitly
   when handlers need to match them (see `users_email_key`).
2. Domain rules. Put pure rules (validation, state transitions, permissions)
   in `apps/api/src/domain/` with unit tests next to them. If the endpoint
   needs a new kind of access, add a variant to `Permission` in
   `domain/role.rs`; the exhaustive matches will not compile until every role
   has a rule for it.
3. Data access. One module per aggregate in `apps/api/src/db/`, plain async
   functions taking `impl PgExecutor<'_>`, queries with `sqlx::query!` or
   `query_as!`. Writes that change workspace data record an audit entry in
   the same transaction (`db::audit::record`).
4. Handler. In `apps/api/src/http/`, with `#[utoipa::path]` documenting every
   status it can return, `security(("session" = []))` unless public, and
   `ValidatedJson<T>` for bodies. Call `user.authorize(&state, workspace_id,
   Permission::X)` before touching data. Register it in `api_router()` in
   `http/mod.rs`.
5. Tests. Integration tests in `apps/api/tests/` through `TestApp`: the happy
   path, validation, and the authorization boundaries (non-member gets 404,
   each role that must be refused gets 403). Add the path to the list in
   `tests/platform.rs`.
6. Regenerate and verify:

   ```sh
   pnpm api:prepare      # refresh .sqlx query metadata
   pnpm api:client       # refresh openapi.json and schema.d.ts
   pnpm api:lint && pnpm api:test
   pnpm typecheck        # the web app must still compile against the new types
   ```

Commit the migration, `.sqlx/`, `packages/api-client/openapi.json` and
`packages/api-client/src/schema.d.ts` together with the code.
