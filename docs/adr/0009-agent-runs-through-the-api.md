# 0009. Agent runs go through the API, which stores them and streams them on

Status: accepted, December 2026

## Context

The agents service (ADR 0005) runs a task and streams its progress over
server-sent events. It keeps runs in memory only, trusts whoever holds its
service token, and knows nothing about users, workspaces or permissions.
The web app needs to start runs, show their progress live, list past runs
and save generated test cases into the library.

The simplest wiring would let the browser call the agents service directly.
That would put the service token, or a second authentication scheme, in
front of a component that was designed to sit behind the API, and every
permission rule would have to be written twice.

## Decision

- **The browser never talks to the agents service.** It calls the API under
  `/v1/workspaces/{id}/agent-runs`, through the same-origin `/api` rewrite
  and the session cookie, like every other request. The API checks
  `Permission::RunAgents` to start or cancel and `Permission::Read` to view,
  answers 404 to non-members, validates the task and its input (GitHub URLs
  only for repository tasks, size caps), and only then calls the agents
  service with the service token.
- **The API persists every run.** `agent_runs` stores the input, status,
  output, deterministic static-analysis facts, usage and error;
  `agent_run_events` stores the progress events. Runs outlive the agents
  service's memory, can be listed and filtered (by task, status, project or
  repository, which gives Repo Quality its score history), and are what
  saved test cases point back to in `source_meta`.
- **One follower per run, inside the API.** A tokio task reads the agents
  service's SSE stream, writes events (deduplicated by `(run_id, seq)`) and
  publishes them on an in-memory broadcast hub. On start the API resumes
  following runs left active, or fails them as `interrupted` when the agents
  service no longer has them.
- **SSE again to the browser.** The browser's `EventSource` gets the stored
  events after `Last-Event-ID`, then live ones from the hub, then a `done`
  event with the run summary, after which the server closes the stream.
  Subscribing before reading the database closes the gap between the two.
- **A limit per workspace** on active runs (default 3), enforced under an
  advisory lock, returns `429 too_many_runs`.

## Alternatives considered

- **Browser to agents service directly**, with a short-lived token minted by
  the API: fewer hops, but a second public surface with its own auth, CORS
  and rate limiting, and the run history would still need the API.
- **WebSockets**: two-way, but nothing needs to flow from the browser during
  a run (cancel is a plain POST). SSE reconnects by itself, carries
  `Last-Event-ID`, and passes through the Next.js rewrite as a normal
  response.
- **Polling only**: simpler, but progress would arrive in steps of the poll
  interval. The web app still falls back to polling when a stream cannot be
  kept open.
- **A Redis queue between API and agents**: useful when runs must survive an
  agents restart or spread across workers. With one agents instance and runs
  of a few minutes, the cost (another moving part, at-least-once handling)
  is not worth it yet.

## Consequences

- One more hop for every event, and the API holds an open connection per
  active run and per watching browser tab. Both are small at this scale.
- Following runs from memory assumes a single API instance. Several
  instances would need a lease per run (for example a `followed_by` column
  with a heartbeat) so that exactly one follows it.
- A restart of the agents service fails its in-flight runs as `interrupted`;
  the user starts them again.
