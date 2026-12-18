# 0002. Axum and SQLx with compile-time checked queries

Status: accepted, December 2026

## Context

The API's main risks are authorization mistakes and SQL drifting from the
schema. An ORM hides SQL; plain strings are checked only at run time.

## Decision

- Axum on Tokio for HTTP, with tower-http middleware (request ids, tracing,
  timeouts, compression, panic catching, CORS).
- SQLx `query!` macros: SQL stays visible and is type-checked against the
  real schema at compile time. Query metadata is committed in `.sqlx/` so
  builds do not need a database.
- `#[sqlx::test]` gives every integration test its own database, so tests
  run in parallel and exercise real constraints.
- Domain rules (roles, permissions, slugs, project keys) are plain Rust with
  no I/O, unit tested in isolation.

## Consequences

- Changing a query requires `pnpm api:prepare`; CI fails if it was skipped.
- Integration tests need Postgres. A dedicated `postgres-test` container
  keeps them away from development data.
