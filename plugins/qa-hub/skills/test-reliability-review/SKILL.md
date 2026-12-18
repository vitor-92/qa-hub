---
name: test-reliability-review
description: Review automated tests for flakiness and false confidence. Use when asked why tests are flaky, intermittent or unreliable, when reviewing test code quality, or when judging whether a passing suite can be trusted.
---

# Test reliability review

A test is reliable when its result depends only on the code under test. It
is unreliable in two directions: it fails when nothing is broken (flaky), or
it passes when something is broken (vacuous). Flaky tests teach a team to
ignore red builds; vacuous tests hide defects behind green ones. Look for
both.

## How to review

Read the test and ask what, other than a defect in the code under test,
could change its outcome: the clock, the network, another test, the machine's
speed, the order of a collection, a random value, leftover data. Then ask the
opposite: if the behavior this test names were deleted, would the test fail?

`references/smells.md` lists the patterns to search for, with the signal for
each and the usual fix. Use it as a search guide, not a checklist to tick:
report a smell only when you can point at the line and explain how it makes
this test's result untrustworthy. A `sleep` in a test that is waiting for a
real two-second debounce it is measuring is not the same finding as a `sleep`
that hopes a request has finished.

## Severity

- High: the test can pass while the behavior is broken, or fails often
  enough that people re-run instead of reading the failure.
- Medium: the outcome depends on environment or order, but only under
  conditions that are uncommon in this project's CI.
- Low: a habit that will cause trouble as the suite grows (shared fixtures,
  magic waits with wide margins).

## What to report

For each finding: the file and line, the smell, the concrete way it can
produce a wrong result here, and a fix written for this codebase's framework.
Group repeated findings ("31 tests wait with fixed sleeps, for example
`checkout.spec.ts:44`") instead of listing every occurrence.

Close with the two or three changes that would improve trust in the suite
the most, such as a shared wait helper or per-test data isolation. Systemic
fixes are worth more than a list of line edits.
