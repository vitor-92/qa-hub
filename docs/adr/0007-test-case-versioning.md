# 0007. Test case versions as immutable snapshots, edits guarded by optimistic concurrency

Status: accepted, December 2026

## Context

A test case changes over its life: steps are reworded, expected results
corrected, priorities raised. Three needs follow:

- Executions, which come next, must record exactly what was run. A result
  against "CHK-T24" is meaningless if CHK-T24's steps changed afterwards.
- Reviewers want to see what changed between two versions and to roll back a
  bad edit, as Zephyr Scale and similar tools allow.
- Several testers edit the same library. Two people with the same case open
  must not silently overwrite each other's work.

The options considered for history were an audit trail of field-level
changes (rebuild any version by replaying them), temporal tables (a
`valid_from`/`valid_to` copy of every row in each table), and a full
snapshot of the case per version.

## Decision

- **One snapshot per version.** Every save that changes a case's content
  (fields, steps and links; not its folder or archived state) increments
  `test_cases.version` and writes the whole content as JSON to
  `test_case_versions (case_id, version)`, in the same transaction. A trigger
  rejects any update of a version row, so history cannot be rewritten.
- **The current state stays relational.** `test_cases`, `test_case_steps` and
  `test_case_links` hold the latest version in columns, so filters, sorting
  and the CSV export query ordinary tables and indexes. Snapshots are read only
  when someone opens the history.
- **Comparison happens in the client.** The API returns any two snapshots;
  the web app diffs them (fields one by one, steps aligned with a longest
  common subsequence so an inserted step does not show every later step as
  changed). The diff is a pure function with unit tests.
- **Restoring is a new version.** Bringing back version 3 of a case at
  version 7 creates version 8 with version 3's content and `restored_from =
  3`. Nothing is deleted; the restore itself is in the history.
- **Optimistic concurrency.** A case update and a restore must send the
  `version` the client last saw. The API locks the row, compares, and answers
  `409 version_conflict` when it moved on. The web app keeps the user's
  unsaved edits on screen and offers to reload the other person's version.
- **Bulk edits are the exception.** Moving 200 cases or setting their status
  in one action does not send per-case versions: the user acts on a
  selection, not on content they read, and failing the whole batch because
  one case was edited meanwhile would be unhelpful. A bulk status or priority
  change still creates a `bulk_edited` version for each case it changes, so
  history stays complete.

## Consequences

- Storage grows with every edit by the size of a whole case (typically a few
  kilobytes). A library of 10,000 cases with 20 versions each is around a
  gigabyte of JSON in the worst case, which Postgres stores compressed; if it
  ever matters, old snapshots can move to cheaper storage without changing
  the model.
- Snapshot JSON is a contract with the past: new content fields need a
  default when deserialized (`#[serde(default)]`), and fields cannot be
  renamed without a migration that rewrites snapshots, which the immutability
  trigger makes a deliberate, visible act.
- Executions can reference `(case_id, version)` with a plain foreign key and
  show the steps as they were when run.
- Last-writer-wins remains for bulk edits; the ADR records that choice so it
  is not mistaken for an oversight.
