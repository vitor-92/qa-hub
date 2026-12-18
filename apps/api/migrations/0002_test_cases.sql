-- Test case library: folders, test cases with steps and links, and an
-- immutable version history. Test cycles and executions (next migration)
-- reference a case together with the version that was executed:
--     foreign key (case_id, case_version) references test_case_versions
-- so a result always points at the exact steps the tester saw.

create type test_case_priority as enum ('critical', 'high', 'medium', 'low');
create type test_case_status as enum ('draft', 'ready', 'deprecated');
create type test_case_type as enum (
    'functional', 'smoke', 'regression', 'integration', 'e2e',
    'performance', 'security', 'usability', 'accessibility'
);
create type test_automation as enum ('manual', 'automated', 'to_automate');
create type test_case_source as enum ('manual', 'ai', 'import');
-- What a reference points at. New kinds (GitHub issue, Azure work item…) are
-- added with `alter type test_link_kind add value`.
create type test_link_kind as enum ('jira_issue', 'url', 'confluence_page');
-- Why a version was written, so the history can say "restored from v2".
create type test_case_change as enum ('created', 'edited', 'restored', 'imported', 'bulk_edited');

-- A tree of folders per project. `parent_id` null means a top-level folder.
create table test_folders (
    id         uuid primary key,
    project_id uuid        not null references projects (id) on delete cascade,
    parent_id  uuid,
    name       text        not null,
    position   integer     not null default 0,
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now(),
    -- Target of the composite foreign keys below, which keep a parent and
    -- the cases of a folder inside the folder's own project.
    constraint test_folders_project_id_key unique (project_id, id),
    -- Deleting a folder deletes its subfolders. The API only deletes folders
    -- whose subtree holds no test cases; the test_cases foreign key backs
    -- that up.
    constraint test_folders_parent_fk foreign key (project_id, parent_id)
        references test_folders (project_id, id) on delete cascade,
    constraint test_folders_not_own_parent check (parent_id is distinct from id),
    -- "/" separates folders in CSV paths such as "Payment/Pix".
    constraint test_folders_name_format check (
        char_length(name) between 1 and 120 and name = btrim(name) and strpos(name, '/') = 0
    )
);

-- Sibling names are unique, ignoring case. Top-level folders use the project
-- id as their "parent" so they are covered too.
create unique index test_folders_sibling_name_key
    on test_folders (project_id, coalesce(parent_id, project_id), lower(name));
create index test_folders_parent_idx on test_folders (parent_id);

-- Next test case number per project. Keys are allocated by locking this row
-- with `insert … on conflict do update … returning`, never with max() + 1,
-- so concurrent creates cannot hand out the same key.
create table test_case_counters (
    project_id  uuid primary key references projects (id) on delete cascade,
    next_number integer not null default 1,
    constraint test_case_counters_positive check (next_number >= 1)
);

create table test_cases (
    id                uuid primary key,
    project_id        uuid               not null references projects (id) on delete cascade,
    -- `{PROJECT_KEY}-T{number}`. Project keys never change, so the key is
    -- stored for search and display.
    number            integer            not null,
    key               text               not null,
    folder_id         uuid,
    title             text               not null,
    objective         text               not null default '',
    preconditions     text               not null default '',
    priority          test_case_priority not null default 'medium',
    status            test_case_status   not null default 'draft',
    type              test_case_type     not null default 'functional',
    automation        test_automation    not null default 'manual',
    labels            text[]             not null default '{}',
    estimated_minutes integer,
    owner_id          uuid               references users (id) on delete set null,
    source            test_case_source   not null default 'manual',
    -- Where the case came from, e.g. the AI run id or the original key of an
    -- imported case.
    source_meta       jsonb,
    -- Bumped by every save that changes the content; clients send the version
    -- they edited and get 409 version_conflict when it moved on.
    version           integer            not null default 1,
    created_by        uuid               references users (id) on delete set null,
    updated_by        uuid               references users (id) on delete set null,
    created_at        timestamptz        not null default now(),
    updated_at        timestamptz        not null default now(),
    archived_at       timestamptz,
    constraint test_cases_project_number_key unique (project_id, number),
    constraint test_cases_project_key_key unique (project_id, key),
    constraint test_cases_folder_fk foreign key (project_id, folder_id)
        references test_folders (project_id, id),
    constraint test_cases_title_length check (char_length(title) between 1 and 255),
    constraint test_cases_number_positive check (number >= 1),
    constraint test_cases_version_positive check (version >= 1),
    constraint test_cases_estimate_range check (estimated_minutes between 1 and 10080)
);

create index test_cases_project_folder_idx on test_cases (project_id, folder_id);
create index test_cases_project_updated_idx on test_cases (project_id, updated_at desc);
create index test_cases_labels_idx on test_cases using gin (labels);
create index test_cases_owner_idx on test_cases (owner_id);

-- The current steps of a case. Saved as a whole list: a save deletes and
-- re-inserts them, so positions are always 1..n without gaps. Executions
-- refer to steps through the version snapshot, not through these ids.
create table test_case_steps (
    id              uuid primary key,
    case_id         uuid    not null references test_cases (id) on delete cascade,
    position        integer not null,
    action          text    not null,
    test_data       text    not null default '',
    expected_result text    not null default '',
    constraint test_case_steps_case_position_key unique (case_id, position)
);

-- Requirements, issues and pages a case covers. Also saved as a whole list.
create table test_case_links (
    id       uuid primary key,
    case_id  uuid           not null references test_cases (id) on delete cascade,
    position integer        not null,
    kind     test_link_kind not null,
    ref      text           not null,
    title    text           not null default '',
    constraint test_case_links_case_position_key unique (case_id, position)
);

-- "Which cases cover PAY-123?" once the Jira integration lands.
create index test_case_links_ref_idx on test_case_links (kind, ref);

-- One immutable snapshot (fields, steps and links as JSON) per version.
create table test_case_versions (
    case_id       uuid             not null references test_cases (id) on delete cascade,
    version       integer          not null,
    snapshot      jsonb            not null,
    change        test_case_change not null,
    -- For `restored`: the version whose content was brought back.
    restored_from integer,
    author_id     uuid             references users (id) on delete set null,
    created_at    timestamptz      not null default now(),
    primary key (case_id, version)
);

create function test_case_versions_immutable() returns trigger
language plpgsql as $$
begin
    raise exception 'test case versions are immutable';
end;
$$;

create trigger test_case_versions_no_update
    before update on test_case_versions
    for each row execute function test_case_versions_immutable();
