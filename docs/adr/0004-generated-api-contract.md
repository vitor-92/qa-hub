# 0004. The Rust API generates the TypeScript client

Status: accepted, December 2026

## Context

Hand-written types on both sides of a language boundary drift silently. A
renamed field shows up as `undefined` in production.

## Decision

- Handlers are annotated with `utoipa`; the OpenAPI document is generated
  from the same router the server runs (`export-openapi` binary).
- `openapi-typescript` turns it into `packages/api-client`, which the web
  app imports. The web app's own API module only re-exports those types.
- CI regenerates both files and fails on any difference. An integration test
  asserts every route is documented with the right security requirement.

## Consequences

- Every API change needs `pnpm api:client` and a commit of the generated
  files, which is also where reviewers see the contract change.
