-- AI agent runs started through the API. The agents service runs the task and
-- keeps it in memory only while it runs; the API owns the run: who started
-- it, its input, every progress event and the validated result. The browser
-- never talks to the agents service (ADR 0009).

create type agent_task as enum (
    'generate-test-cases',
    'design-tests-from-repository',
    'audit-repository',
    'plan-test-gaps',
    'write-test-documentation'
);

create type agent_run_status as enum ('queued', 'running', 'succeeded', 'failed', 'cancelled');

create table agent_runs (
    id                 uuid primary key,
    workspace_id       uuid             not null references workspaces (id) on delete cascade,
    project_id         uuid             references projects (id) on delete set null,
    task               agent_task       not null,
    -- Provider asked for (`claude-code`, `codex`, `ollama`, `replay`). The
    -- agents service may substitute `replay` in demo mode; `provider` is then
    -- updated to what actually ran.
    provider           text             not null,
    status             agent_run_status not null default 'queued',
    -- A human name for lists: the requirement's title, the repository URL.
    label              text             not null,
    -- `https://github.com/owner/repo` for repository tasks, to group audits.
    repository_url     text,
    input              jsonb            not null,
    output             jsonb,
    -- Deterministic facts from `qa-analyze`, kept apart from the model's output.
    static_analysis    jsonb,
    error_code         text,
    error_message      text,
    model              text,
    input_tokens       bigint,
    output_tokens      bigint,
    cost_usd           double precision,
    turns              integer,
    duration_ms        bigint,
    -- The id the agents service gave the run.
    remote_run_id      text,
    created_by         uuid             references users (id) on delete set null,
    created_at         timestamptz      not null default now(),
    started_at         timestamptz,
    finished_at        timestamptz,
    constraint agent_runs_label_length check (char_length(label) between 1 and 200),
    constraint agent_runs_finished_has_time check (
        (status in ('queued', 'running')) = (finished_at is null)
    ),
    constraint agent_runs_failed_has_error check (status <> 'failed' or error_message is not null)
);

create index agent_runs_workspace_created_idx on agent_runs (workspace_id, created_at desc);
-- The per-workspace concurrency limit counts these.
create index agent_runs_active_idx on agent_runs (workspace_id) where status in ('queued', 'running');
create index agent_runs_repository_idx on agent_runs (workspace_id, repository_url, created_at desc)
    where repository_url is not null;

-- Progress events in the order the agents service sent them. `seq` starts at
-- 1 and is the SSE event id the browser sends back in `Last-Event-ID`.
create table agent_run_events (
    run_id  uuid        not null references agent_runs (id) on delete cascade,
    seq     integer     not null,
    type    text        not null,
    payload jsonb       not null,
    at      timestamptz not null default now(),
    primary key (run_id, seq),
    constraint agent_run_events_seq_positive check (seq >= 1)
);
