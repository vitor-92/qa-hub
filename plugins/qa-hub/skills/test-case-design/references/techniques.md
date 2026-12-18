# Test design techniques, with worked examples

## Equivalence partitioning and boundary values

Rule: "Discount code is valid for orders from 50.00 to 500.00 inclusive."

Partitions: below range, in range, above range, and not a number. One
representative from each is enough for partitioning. Boundaries then add the
values where off-by-one defects live:

| Value  | Expected | Why this value                 |
|--------|----------|--------------------------------|
| 49.99  | rejected | just below the lower bound     |
| 50.00  | accepted | lower bound, inclusive         |
| 500.00 | accepted | upper bound, inclusive         |
| 500.01 | rejected | just above the upper bound     |
| 0      | rejected | natural zero                   |
| -50.00 | rejected | sign handling                  |
| "abc"  | rejected | invalid partition              |

Also ask what the precision is. If amounts have two decimals, 49.995 is a
question for the requirement, not a test to guess at.

## Decision table

Rule: "Free shipping when the customer is a member and the order is over
100, or when a free-shipping coupon is applied. Coupons do not apply to
oversized items."

| Rule | Member | Over 100 | Coupon | Oversized | Free shipping |
|------|--------|----------|--------|-----------|---------------|
| 1    | yes    | yes      | -      | -         | yes           |
| 2    | yes    | no       | no     | -         | no            |
| 3    | no     | -        | yes    | no        | yes           |
| 4    | no     | -        | yes    | yes       | no            |
| 5    | no     | -        | no     | -         | no            |

One test per rule. A dash means the condition does not affect the outcome;
choose any value and say which. The table also exposes a gap: a member over
100 with an oversized item. Raise it as an open question.

## State transition

States of a test execution: Not run, In progress, Passed, Failed, Blocked.

Test every allowed transition once, and at least the refused transitions that
would corrupt data, such as Passed back to Not run without a re-run, or
recording a result on an execution in a closed cycle. A refused transition
needs an expected result too: the state is unchanged and the user is told why.

## Pairwise

Options: browser (Chrome, Firefox, Safari), plan (Free, Pro), locale (en,
pt-BR). All combinations are 12 runs. Pairwise covers every pair of values in
6. Use it for configuration coverage, never for business rules, where the
specific combination is the point.

## Flow and error paths

For "checkout with a saved card": one happy path, then for each step ask what
can go wrong and who notices. Card declined, session expired mid-flow, payment
provider times out, user double-clicks Pay, item goes out of stock between
cart and payment. Each one needs a stated outcome for the user and for the
data (is there an order, was the card charged).
