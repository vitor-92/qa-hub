# Architecture decision records

Each record states a decision, the context that forced it, and what it costs.
Records are immutable once accepted; a later record supersedes an earlier one.

| # | Decision |
|---|---|
| [0001](0001-polyglot-monorepo.md) | One monorepo with a Rust API and TypeScript web and agents |
| [0002](0002-rust-api-axum-sqlx.md) | Axum and SQLx with compile-time checked queries for the API |
| [0003](0003-opaque-sessions.md) | Opaque server-side sessions instead of JWTs |
| [0004](0004-generated-api-contract.md) | The Rust API generates the TypeScript client |
| [0005](0005-agents-service-and-plugin.md) | A separate agent service, skills in a Claude Code plugin |
| [0006](0006-untrusted-repositories.md) | Repositories under analysis are untrusted input |
| [0007](0007-test-case-versioning.md) | Test case versions as immutable snapshots, edits guarded by optimistic concurrency |
| [0008](0008-evidence-storage.md) | Evidence behind a storage trait, served only through the API |
| [0009](0009-agent-runs-through-the-api.md) | Agent runs go through the API, which stores them and streams them to the browser over SSE |
| [0010](0010-integration-credentials.md) | Integration credentials encrypted at rest with AES-256-GCM, sites limited to Atlassian Cloud |
