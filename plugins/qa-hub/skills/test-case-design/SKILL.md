---
name: test-case-design
description: Design test cases from a requirement, user story, API contract or piece of code. Use when asked to write, generate, derive or review test cases, test scenarios or acceptance tests, and when turning acceptance criteria into something a tester can execute.
---

# Test case design

A test case earns its place by being able to fail for a reason nobody has
checked yet. The goal is the smallest set of cases that would catch the
defects this feature is likely to have, written so that someone who has never
seen the feature can run them and get the same verdict you would.

## Work from the source, not from imagination

Read the requirement or the code first and list what it actually promises:
inputs, outputs, state changes, rules, error handling, limits. Each test case
must trace back to one of those. If the source is silent or contradictory on
something that matters (what happens at the limit, who is allowed, what the
error says), do not invent the expected result. Record it as an open question;
an ambiguity found before coding is the cheapest defect there is.

## Choose techniques by the shape of the behavior

Pick the technique that matches what you are looking at, and say which one
produced each case. `references/techniques.md` has a worked example of each.

- Input with ranges or categories: equivalence partitioning, then boundary
  values on every edge of every partition.
- Several conditions that combine into an outcome: a decision table. Cover
  each rule once rather than every combination.
- Behavior that depends on what happened before (order status, session,
  wizard step): state transitions, including the transitions that must be
  refused.
- Many independent options (browser, plan, locale): pairwise combinations.
- A flow through the system: one happy path end to end, then the alternate
  and failure paths that branch from it.

Then add what techniques do not produce on their own: permissions (each role,
plus signed out), concurrency (two users, double submit), data lifecycle
(create, edit, delete, what remains), and the error paths of every external
dependency.

## What a good case looks like

- The title states the condition and the expected outcome, such as "Transfer
  above daily limit is rejected with the remaining limit shown". Not
  "Test transfer".
- One reason to fail. If a case checks two unrelated things, split it.
- Preconditions name concrete state and data ("account with balance 100.00"),
  never "valid account".
- Each step is one action with one observable expected result. "Works
  correctly" is not observable; "status changes to Shipped and the customer
  receives the tracking email" is.
- Concrete test data, chosen for a reason. Use the boundary value itself, not
  "a large number".
- Independent of other cases: it sets up what it needs and can run alone, in
  any order.

## Priorities

Rank by what a failure would cost, not by how easy the case is to write.

- Critical: money, data loss, security, legal, or a flow with no workaround.
- High: a main flow breaks but a workaround exists.
- Medium: secondary flows and important error handling.
- Low: cosmetic details and rare combinations.

A set where everything is High has not been prioritized. Expect most cases to
land in Medium.

## Before you hand the set over

- Every rule in the source has a case that would fail if the rule broke.
- Every boundary has cases on both sides of it.
- Negative cases outnumber the happy path; that is normal.
- No two cases would always pass or fail together. Delete the duplicate.
- Recommend automation only where the check is stable and repeatable, and
  name the level (unit, API, UI). Push each check to the lowest level that
  can prove it.
