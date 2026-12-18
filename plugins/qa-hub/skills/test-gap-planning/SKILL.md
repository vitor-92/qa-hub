---
name: test-gap-planning
description: Turn an audit of existing tests into a prioritized plan of the tests to write next. Use when asked what to test next, to plan test coverage, to build a test strategy or roadmap for a codebase, or to decide where testing effort should go.
---

# Test gap planning

A plan is useful when a team with two free days knows exactly what to build
first and why. It is not a list of everything that lacks a test.

## Rank by risk, not by coverage

For each gap, estimate two things and say what you based them on:

- Impact if it breaks: money, data integrity, security, legal exposure, how
  many users, whether there is a workaround.
- Likelihood that it breaks: how often the code changes (commit history), how
  complex it is (branching, state, concurrency), how many defects it already
  had, how many callers depend on it.

High impact and high likelihood go first. Low impact and low likelihood are
listed as accepted risk, so that leaving them untested is a decision and not
an oversight. Raising a coverage percentage is never a goal in itself.

## Choose the cheapest level that can prove it

Place each proposed test at the lowest level where the defect would be
visible: a pricing rule belongs in a unit test, a query in an integration
test with a real database, the wiring between services in a contract test,
and only a handful of business-critical journeys in end-to-end tests. If the
code cannot be tested at the right level without a refactor, say so and plan
the refactor as its own item.

## Fix trust before adding volume

If the audit found tests that are flaky or cannot fail, put repairing them
ahead of new tests. New tests added to a suite people ignore are wasted, and
a quarantine list with owners is a legitimate first milestone.

## Shape of the plan

- A short statement of the current risk: what could reach production
  unnoticed today.
- Milestones a team could finish in one to two weeks each. Every milestone
  has a goal stated as a risk removed ("a broken refund calculation is caught
  in CI"), the test cases to write (use the `test-case-design` skill for the
  cases themselves), the level and tooling, and a rough size.
- What is deliberately left out, and why.
- How to keep it from regressing: a CI gate, a coverage threshold on the
  critical modules only, a rule that bug fixes arrive with a test.

Be concrete about locations. "Add tests for billing" is a wish;
"`InvoiceService.applyProration` has no tests and 9 branches; add unit tests
for the mid-cycle upgrade, downgrade and leap-year cases" is a task.
