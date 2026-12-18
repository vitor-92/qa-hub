-- Integrations (Atlassian: Jira and Confluence) and the Docs module.
--
-- Connection secrets are encrypted by the API with AES-256-GCM before they
-- reach this table (see ADR 0010); the database never sees a plaintext token.

create type integration_kind as enum ('atlassian');
create type integration_status as enum ('connected', 'failing');

create table integration_connections (
    id                uuid primary key,
    workspace_id      uuid               not null references workspaces (id) on delete cascade,
    kind              integration_kind   not null,
    -- The site, e.g. https://acme.atlassian.net, without a trailing slash.
    base_url          text               not null,
    account_email     text               not null,
    -- The display name Atlassian returned for the account at the last check.
    account_name      text               not null default '',
    -- key version (1 byte) || nonce (12 bytes) || ciphertext and tag.
    secret_ciphertext bytea              not null,
    -- The key version again, so a rotation can find rows still on an old key.
    key_version       smallint           not null,
    -- Last four characters of the token, the only part ever shown.
    secret_hint       text               not null,
    status            integration_status not null default 'connected',
    last_checked_at   timestamptz,
    -- Why the last check failed; null when it passed.
    last_check_error  text,
    created_by        uuid               references users (id) on delete set null,
    created_at        timestamptz        not null default now(),
    updated_at        timestamptz        not null default now(),
    constraint integration_connections_workspace_kind_key unique (workspace_id, kind),
    constraint integration_connections_hint_length check (char_length(secret_hint) <= 4),
    constraint integration_connections_key_version check (key_version between 0 and 255)
);

-- Where a project files its Jira issues and publishes its Confluence pages.
create table project_integration_settings (
    project_id                uuid primary key references projects (id) on delete cascade,
    workspace_id              uuid        not null references workspaces (id) on delete cascade,
    jira_project_key          text,
    jira_bug_issue_type_id    text,
    jira_bug_issue_type_name  text,
    jira_test_issue_type_id   text,
    jira_test_issue_type_name text,
    confluence_space_id       text,
    confluence_space_key      text,
    confluence_parent_page_id text,
    updated_by                uuid        references users (id) on delete set null,
    updated_at                timestamptz not null default now()
);

create type jira_issue_purpose as enum ('bug', 'test_case');

-- Issues QA Hub created in Jira, so a second "create" for the same attempt
-- or case can be noticed.
create table jira_issues_created (
    id           uuid primary key,
    workspace_id uuid               not null references workspaces (id) on delete cascade,
    project_id   uuid               not null references projects (id) on delete cascade,
    purpose      jira_issue_purpose not null,
    issue_id     text               not null,
    issue_key    text               not null,
    issue_url    text               not null,
    execution_id uuid               references test_executions (id) on delete cascade,
    run_id       uuid               references test_execution_runs (id) on delete cascade,
    case_id      uuid               references test_cases (id) on delete cascade,
    created_by   uuid               references users (id) on delete set null,
    created_at   timestamptz        not null default now(),
    constraint jira_issues_created_source check (
        (purpose = 'bug' and run_id is not null and execution_id is not null)
        or (purpose = 'test_case' and case_id is not null)
    )
);

create index jira_issues_created_run_idx on jira_issues_created (run_id) where run_id is not null;
create index jira_issues_created_case_idx on jira_issues_created (case_id) where case_id is not null;

-- Docs: QA documents written in Markdown and published to Confluence.
create type document_kind as enum ('test_plan', 'test_strategy', 'release_test_report', 'other');
create type document_source as enum ('manual', 'cycle_report', 'ai');

create table documents (
    id                          uuid primary key,
    workspace_id                uuid            not null references workspaces (id) on delete cascade,
    project_id                  uuid            references projects (id) on delete set null,
    title                       text            not null,
    kind                        document_kind   not null,
    body                        text            not null default '',
    source                      document_source not null default 'manual',
    source_meta                 jsonb,
    -- Bumped by every edit; a PATCH must send the version it was made on.
    version                     integer         not null default 1,
    created_by                  uuid            references users (id) on delete set null,
    updated_by                  uuid            references users (id) on delete set null,
    created_at                  timestamptz     not null default now(),
    updated_at                  timestamptz     not null default now(),
    -- Confluence sync state.
    confluence_page_id          text,
    confluence_space_id         text,
    confluence_page_url         text,
    -- The document version last published, and the page version it produced.
    published_version           integer,
    remote_version              integer,
    published_at                timestamptz,
    published_by                uuid            references users (id) on delete set null,
    last_sync_error             text,
    constraint documents_title_length check (char_length(title) between 1 and 200),
    constraint documents_body_length check (char_length(body) <= 200000),
    constraint documents_version_positive check (version >= 1)
);

create index documents_workspace_idx on documents (workspace_id, updated_at desc);
create index documents_project_idx on documents (project_id) where project_id is not null;
