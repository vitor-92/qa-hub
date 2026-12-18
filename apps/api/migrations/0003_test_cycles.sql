-- Test cycles and executions, with re-run history and evidence files.
--
--   test_cycles            a planned round of testing, keyed CHK-C3
--   test_executions        one case in one cycle, pinned to a case version
--   test_execution_runs    each attempt at an execution; re-runs add rows
--   test_step_results      the outcome of each pinned step in one attempt
--   test_execution_defects bugs found, as links like the ones on cases
--   evidence_files         metadata of uploaded files; bytes live in storage

create type test_cycle_status as enum ('planned', 'in_progress', 'done');
create type test_execution_status as enum (
    'not_run', 'in_progress', 'passed', 'failed', 'blocked', 'skipped'
);
create type test_step_status as enum ('not_run', 'passed', 'failed', 'blocked', 'skipped');

-- Targets for composite foreign keys that keep an execution's case inside
-- its cycle's project.
alter table test_cases add constraint test_cases_project_id_key unique (project_id, id);

create table test_cycle_counters (
    project_id  uuid primary key references projects (id) on delete cascade,
    next_number integer not null default 1,
    constraint test_cycle_counters_positive check (next_number >= 1)
);

create table test_cycles (
    id            uuid primary key,
    project_id    uuid              not null references projects (id) on delete cascade,
    number        integer           not null,
    -- `{PROJECT_KEY}-C{number}`, allocated like case keys.
    key           text              not null,
    name          text              not null,
    description   text              not null default '',
    -- Set by people; the first recorded result moves a planned cycle to
    -- in_progress. See docs/architecture.md.
    status        test_cycle_status not null default 'planned',
    environment   text              not null default '',
    build         text              not null default '',
    planned_start date,
    planned_end   date,
    owner_id      uuid              references users (id) on delete set null,
    created_by    uuid              references users (id) on delete set null,
    updated_by    uuid              references users (id) on delete set null,
    created_at    timestamptz       not null default now(),
    updated_at    timestamptz       not null default now(),
    archived_at   timestamptz,
    constraint test_cycles_project_id_key unique (project_id, id),
    constraint test_cycles_project_number_key unique (project_id, number),
    constraint test_cycles_project_key_key unique (project_id, key),
    constraint test_cycles_name_length check (char_length(name) between 1 and 200),
    constraint test_cycles_dates check (planned_end is null or planned_start is null or planned_end >= planned_start)
);

create index test_cycles_project_created_idx on test_cycles (project_id, created_at desc);

create table test_executions (
    id           uuid primary key,
    project_id   uuid                  not null,
    cycle_id     uuid                  not null,
    case_id      uuid                  not null,
    -- The case version this execution runs. Pinned when the case is added;
    -- "refresh" moves it to the latest version.
    case_version integer               not null,
    -- Order in the cycle.
    position     integer               not null,
    assignee_id  uuid                  references users (id) on delete set null,
    -- Copied from the latest attempt (not_run before the first one), so the
    -- cycle's table, filters and counts read one row per execution. Written
    -- only by db::test_executions, in the transaction that changes the attempt.
    status       test_execution_status not null default 'not_run',
    attempts     integer               not null default 0,
    executed_by  uuid                  references users (id) on delete set null,
    executed_at  timestamptz,
    added_by     uuid                  references users (id) on delete set null,
    created_at   timestamptz           not null default now(),
    updated_at   timestamptz           not null default now(),
    constraint test_executions_cycle_fk foreign key (project_id, cycle_id)
        references test_cycles (project_id, id) on delete cascade,
    constraint test_executions_case_fk foreign key (project_id, case_id)
        references test_cases (project_id, id) on delete cascade,
    constraint test_executions_version_fk foreign key (case_id, case_version)
        references test_case_versions (case_id, version),
    constraint test_executions_cycle_case_key unique (cycle_id, case_id),
    constraint test_executions_attempts_positive check (attempts >= 0)
);

create index test_executions_cycle_position_idx on test_executions (cycle_id, position);
create index test_executions_case_idx on test_executions (case_id);
create index test_executions_assignee_idx on test_executions (assignee_id);

-- One attempt at an execution. "Run again" adds an attempt and keeps the
-- earlier ones, which is what the flaky-test report reads.
create table test_execution_runs (
    id                uuid primary key,
    execution_id      uuid                  not null references test_executions (id) on delete cascade,
    attempt           integer               not null,
    -- The case version this attempt ran.
    case_version      integer               not null,
    status            test_execution_status not null default 'in_progress',
    -- What the step results suggested when the status was last set, and
    -- whether the person chose something else.
    suggested_status  test_execution_status,
    status_overridden boolean               not null default false,
    comment           text                  not null default '',
    -- Time spent, from the player's timer or typed in.
    duration_seconds  integer,
    started_by        uuid                  references users (id) on delete set null,
    started_at        timestamptz           not null default now(),
    -- Who recorded the final result, and when.
    executed_by       uuid                  references users (id) on delete set null,
    executed_at       timestamptz,
    updated_at        timestamptz           not null default now(),
    constraint test_execution_runs_attempt_key unique (execution_id, attempt),
    constraint test_execution_runs_attempt_positive check (attempt >= 1),
    constraint test_execution_runs_not_not_run check (status <> 'not_run'),
    constraint test_execution_runs_duration_range check (duration_seconds between 0 and 604800)
);

create index test_execution_runs_executed_idx on test_execution_runs (executed_at);

create table test_step_results (
    run_id        uuid             not null references test_execution_runs (id) on delete cascade,
    -- 1-based position of the step in the attempt's case version.
    position      integer          not null,
    status        test_step_status not null default 'not_run',
    actual_result text             not null default '',
    updated_by    uuid             references users (id) on delete set null,
    updated_at    timestamptz      not null default now(),
    primary key (run_id, position),
    constraint test_step_results_position_positive check (position >= 1)
);

create table test_execution_defects (
    id           uuid primary key,
    execution_id uuid           not null references test_executions (id) on delete cascade,
    position     integer        not null,
    kind         test_link_kind not null,
    ref          text           not null,
    title        text           not null default '',
    constraint test_execution_defects_position_key unique (execution_id, position)
);

create index test_execution_defects_ref_idx on test_execution_defects (kind, ref);

-- Metadata of an evidence file. The bytes are in the configured storage
-- under `object_key`; deleting a row here does not delete them, so the API
-- deletes the object after the transaction commits.
create table evidence_files (
    id            uuid primary key,
    workspace_id  uuid        not null references workspaces (id) on delete cascade,
    execution_id  uuid        not null references test_executions (id) on delete cascade,
    run_id        uuid        not null references test_execution_runs (id) on delete cascade,
    -- The step the file belongs to; null for the execution as a whole.
    step_position integer,
    object_key    text        not null,
    filename      text        not null,
    -- Sniffed from the file's first bytes, never taken from the client.
    content_type  text        not null,
    size_bytes    bigint      not null,
    sha256        text        not null,
    uploaded_by   uuid        references users (id) on delete set null,
    created_at    timestamptz not null default now(),
    constraint evidence_files_object_key_key unique (object_key),
    constraint evidence_files_size_positive check (size_bytes > 0),
    constraint evidence_files_sha256_format check (sha256 ~ '^[0-9a-f]{64}$')
);

create index evidence_files_execution_idx on evidence_files (execution_id, created_at);
