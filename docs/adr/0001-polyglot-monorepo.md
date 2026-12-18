# 0001. One monorepo with a Rust API and TypeScript web and agents

Status: accepted, December 2026

## Context

QA Hub needs a web UI, an API with non-trivial authorization, CPU-heavy work
(parsing repositories, coverage reports, bulk test data) and an AI
orchestration layer. The agent tooling (Claude Agent SDK and model SDKs) is
published for TypeScript and Python.

## Decision

- Rust for the API and for CPU-bound engines: parallel work across cores
  without a single event loop, predictable memory, and a type system that
  makes invalid states hard to represent.
- TypeScript for the web app and the agent service, where the ecosystem is.
- One repository, with pnpm workspaces and Turborepo for TypeScript and a
  Cargo workspace for Rust, so a contract change lands in a single commit.

## Consequences

- Two toolchains in CI and for contributors. Mitigated by root `pnpm` scripts
  that wrap both, and by Docker Compose for infrastructure.
- Compile times are longer than Node's. Mitigated with `cargo-chef` image
  layers, `Swatinem/rust-cache` in CI and optimized hashing crates in debug.
- Types cross the language boundary only through the generated contract
  (ADR 0004).
