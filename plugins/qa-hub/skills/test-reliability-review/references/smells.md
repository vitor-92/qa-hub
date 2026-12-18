# Reliability smells

Search signals are regular expressions to adapt to the language in front of
you. A match is a place to look, not a finding.

## Tests that fail without a defect (flaky)

| Smell | Signal | Why it is unreliable | Usual fix |
|---|---|---|---|
| Fixed sleep | `sleep\(`, `waitForTimeout`, `Thread\.sleep`, `time\.sleep` | Passes or fails with machine speed | Wait for the condition (element, response, event) with a timeout |
| Real clock | `Date\.now`, `new Date\(\)`, `datetime\.now`, `LocalDate\.now` | Fails at midnight, month end, DST, other time zones | Inject or freeze the clock |
| Real network | hosts other than localhost in tests, no mock layer | Depends on a third party being up and fast | Stub at the HTTP boundary or use a contract test |
| Shared mutable state | module-level variables, static fields, fixtures mutated in tests, one database for all tests | Result depends on which tests ran before | Fresh state per test; isolate data per test |
| Order dependence | tests that read data created by an earlier test, numbered test names | Breaks under parallel or shuffled execution | Each test arranges its own data |
| Unseeded randomness | `Math\.random`, `random\.`, `uuid` in assertions, faker without a seed | A failure cannot be reproduced | Seed the generator and print the seed on failure |
| Unordered collections | asserting the order of a query without `order by`, of map or set iteration | Order is not guaranteed | Sort before asserting or assert on a set |
| Race with async work | missing `await`, assertions right after firing an event, unawaited promises | Assertion runs before the work finishes | Await the work or poll for the outcome |
| Resource leaks | servers, ports, files or timers not released | Later tests fail or hang | Tear down in `afterEach` or use scoped fixtures |
| Built-in retries | `retries:`, `flaky`, `@Retry`, re-run steps in CI | Hides the cause and doubles the runtime | Fix the cause; keep retries only as a tracked, temporary measure |

## Tests that pass with a defect (vacuous)

| Smell | Signal | Why it is unreliable | Usual fix |
|---|---|---|---|
| No assertion | test bodies without `expect`, `assert`, `should` | Only checks that nothing threw | Assert the observable outcome |
| Asserting the mock | `toHaveBeenCalled` as the only check, mocking the unit under test | Verifies the test setup, not the behavior | Assert on results or state; mock only the boundary |
| Swallowed failure | `try`/`catch` around the act step, `catch {}`, `.catch(() => {})` | An exception turns into a pass | Let it throw, or assert on the error |
| Conditional assertion | `if` around `expect`, early `return` in a test | The assertion may never run | Make the precondition a hard assertion |
| Skipped or focused | `\.skip`, `xit`, `@Ignore`, `@Disabled`, `\.only`, `fdescribe` | The test does not run, or hides the rest | Fix or delete; never commit `.only` |
| Weak assertion | `toBeTruthy`, `not.toBeNull`, `toBeDefined` on a rich result | Almost any value passes | Assert the specific value or shape |
| Unreviewed snapshot | large snapshots, snapshots updated in bulk | Changes are accepted without reading | Small, focused snapshots or explicit assertions |
| Tautology | expected value computed with the same code as the actual | Cannot fail | Use a literal expected value |
