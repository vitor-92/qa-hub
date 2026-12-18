//! Docs: a test plan for the 2.3 release and the checkout test strategy, in
//! Markdown, attached to the CHK project. They are not published: no
//! Atlassian site is seeded, since there are no real credentials to seed.

use anyhow::{Context, Result};
use sqlx::PgConnection;
use time::{Duration, OffsetDateTime};

use super::{SectionReport, SeedContext};
use crate::{
    db::{
        self,
        documents::{DocumentFilter, NewDocument},
    },
    domain::document::{DocumentKind, DocumentSource},
};

const PROJECT_KEY: &str = "CHK";

struct SeedDocument {
    title: &'static str,
    kind: DocumentKind,
    author: &'static str,
    written_days_ago: i64,
    body: &'static str,
}

const DOCUMENTS: [SeedDocument; 2] = [
    SeedDocument {
        title: "Release 2.3 test plan",
        kind: DocumentKind::TestPlan,
        author: "lead@qahub.dev",
        written_days_ago: 4,
        body: RELEASE_PLAN,
    },
    SeedDocument {
        title: "Checkout test strategy",
        kind: DocumentKind::TestStrategy,
        author: "demo@qahub.dev",
        written_days_ago: 40,
        body: STRATEGY,
    },
];

const RELEASE_PLAN: &str = r#"# Release 2.3 test plan

**Product:** Checkout (web store) · **Build:** 2.3.0-rc.1 · **Owner:** Lena Lead

## Scope

Release 2.3 changes how shoppers pay and how orders are confirmed:

- Pix payments with a QR code that expires after 15 minutes
- Coupon rules: one coupon per order, applied before shipping
- Order confirmation e-mail sent from the new notification service

### Out of scope

- The mobile app (covered by the MOB project in its own cycle)
- Partner API changes, which ship with 2.4

## Approach

| Level | What | Where |
|---|---|---|
| Smoke | Critical paths on every release candidate | Pre-production, cycle *Release 2.3 smoke* |
| Regression | The full checkout suite | Staging, sprint regression cycles |
| Exploratory | Two 60-minute sessions on Pix edge cases | Staging |
| Performance | Confirmation e-mail latency under 50 orders/minute | Pre-production |

Automated UI checks run on every merge; manual cases cover what needs a
real device, a real bank app or a human judgment call.

## Entry criteria

- [x] Release candidate deployed to pre-production
- [x] Payment gateway sandbox reachable
- [ ] Notification service load test signed off

## Exit criteria

- 100% of critical cases executed, pass rate of at least 95%
- No open defect of priority *High* or above
- Every failed case has a defect linked

## Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Gateway sandbox outages | Blocked payment cases | Rerun blocked cases the next morning |
| E-mail delays under load | Shoppers think the order failed | Performance run before go/no-go |
| Pix QR countdown after tab switches | Expired payments | Targeted exploratory session |

## Schedule

1. Smoke on rc.1: two days
2. Fixes and rc.2 smoke: one day
3. Go/no-go meeting with product and engineering leads
"#;

const STRATEGY: &str = r#"# Checkout test strategy

How the QA team tests the checkout of the web store: what we test, at which
level, and what "done" means.

## Principles

1. **Risk first.** Payment, pricing and order confirmation get the deepest
   coverage; cosmetic pages get smoke checks.
2. **Test where it is cheapest.** Rules go in unit and API tests; the UI
   suite covers journeys, not every rule.
3. **Every defect gets a regression case** in the library before it is closed.

## Test levels

| Level | Owner | Runs |
|---|---|---|
| Unit and API | Developers | Every commit |
| UI journeys (automated) | QA | Every merge to main |
| Manual regression | QA | Once per sprint, in a test cycle |
| Exploratory | QA and product | New features, before release |

## Environments

- **Staging:** sprint regression, with the payment gateway sandbox
- **Pre-production:** release smoke, production-like data volumes

## Test data

Generated per run with the Test Data tools: CPF, CNPJ and card numbers that
pass validation but belong to nobody. Never copy production data.

## Defects

Bugs are filed in Jira from the failed execution, with the steps, the actual
result and the evidence attached. Priority follows impact on the shopper,
not on the team.

## Reporting

Each cycle ends with a release test report in Docs: pass rate, failed and
blocked cases with their defects, and a go/no-go recommendation.
"#;

pub(super) async fn seed(conn: &mut PgConnection, ctx: &mut SeedContext) -> Result<()> {
    let mut report = SectionReport::new("documents");
    let workspace_id = ctx.workspace()?;
    let project = db::projects::list(&mut *conn, workspace_id, None)
        .await?
        .into_iter()
        .find(|p| p.key == PROJECT_KEY)
        .context("project CHK must be seeded first")?;
    let existing =
        db::documents::list(&mut *conn, workspace_id, &DocumentFilter::default()).await?;
    let now = OffsetDateTime::now_utc();

    for document in &DOCUMENTS {
        if existing.iter().any(|row| row.title == document.title) {
            report.unchanged += 1;
            continue;
        }
        db::documents::insert(
            &mut *conn,
            NewDocument {
                workspace_id,
                project_id: Some(project.id),
                title: document.title,
                kind: document.kind,
                body: document.body,
                source: DocumentSource::Manual,
                source_meta: None,
                created_by: Some(ctx.user(document.author)?),
                at: Some(now - Duration::days(document.written_days_ago)),
            },
        )
        .await?;
        report.created += 1;
    }

    ctx.report.push(report);
    Ok(())
}
