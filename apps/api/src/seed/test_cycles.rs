//! Demo test cycles for the CHK project: two finished sprint regressions and
//! a release smoke test in progress, with step results, re-runs, defect links
//! and screenshot evidence.
//!
//! The results are written so the reports have something to say: a few
//! failures with defects, a blocked and a skipped execution, and three cases
//! that flip between passed and failed across cycles and re-runs, which the
//! flaky report picks up. A cycle that already exists (by name) is left
//! alone, so the seed never duplicates executions or evidence.

use std::collections::HashMap;

use anyhow::{Context, Result, anyhow};
use axum::body::Bytes;
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use time::{Duration, OffsetDateTime, Time};
use uuid::Uuid;

use super::{DEMO_EMAIL, SectionReport, SeedContext, png::Canvas};
use crate::{
    db::{
        self,
        audit::AuditEntry,
        evidence::NewEvidence,
        test_cycles::CycleFields,
        test_executions::{ExecutionFilter, RunResult},
    },
    domain::{
        execution::{CycleStatus, ExecutionStatus, StepStatus, suggest_status},
        test_case::{Link, LinkKind},
    },
    storage::{ObjectKey, Storage},
};

const PROJECT_KEY: &str = "CHK";
const TESTERS: [&str; 3] = ["tester@qahub.dev", "lead@qahub.dev", DEMO_EMAIL];

/// One attempt at an execution.
#[derive(Debug, Clone, Copy)]
enum Outcome {
    Pass,
    /// Fails at step `step` (1-based) with this actual result.
    Fail(usize, &'static str),
    /// Blocked at step `step` (1-based).
    Block(usize, &'static str),
    /// Skipped with this comment; no step results.
    Skip(&'static str),
    /// Started: the first `n` steps passed, no overall status yet.
    Partial(usize),
}

/// A screenshot attached to the last attempt of an execution.
#[derive(Debug, Clone, Copy)]
struct Screenshot {
    filename: &'static str,
    /// The step it belongs to; `None` attaches it to the execution.
    step: Option<i32>,
    failing: bool,
}

#[derive(Debug, Clone, Copy)]
struct Planned {
    /// Case number in CHK: 7 is CHK-T7.
    case: i32,
    attempts: &'static [Outcome],
    defects: &'static [(LinkKind, &'static str, &'static str)],
    screenshot: Option<Screenshot>,
}

const fn result(case: i32, attempts: &'static [Outcome]) -> Planned {
    Planned {
        case,
        attempts,
        defects: &[],
        screenshot: None,
    }
}

#[derive(Debug)]
struct SeedCycle {
    name: &'static str,
    description: &'static str,
    status: CycleStatus,
    environment: &'static str,
    build: &'static str,
    started_days_ago: i64,
    length_days: i64,
    cases: &'static [i32],
    /// Cases not listed in `results` pass when this is set, and are left
    /// not run otherwise.
    others_pass: bool,
    results: &'static [Planned],
}

/// Every CHK case that is ready to run (drafts and deprecated ones left out).
const REGRESSION: &[i32] = &[
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 21, 23, 24, 26, 28, 29, 30,
    31, 32, 33, 34,
];

const CYCLES: [SeedCycle; 3] = [
    SeedCycle {
        name: "Sprint 41 regression",
        description: "Full checkout regression for the 2.1 release, run on staging.",
        status: CycleStatus::Done,
        environment: "Staging",
        build: "2.1.0",
        started_days_ago: 30,
        length_days: 4,
        cases: REGRESSION,
        others_pass: true,
        results: &[
            result(
                2,
                &[
                    Outcome::Fail(3, "Quantity 99 was rejected with \"Maximum is 98\"."),
                    Outcome::Pass,
                ],
            ),
            Planned {
                case: 19,
                attempts: &[Outcome::Fail(
                    3,
                    "The fourth attempt with a wrong CVV still reached the gateway; no block message.",
                )],
                defects: &[(
                    LinkKind::JiraIssue,
                    "SHOP-1203",
                    "CVV attempts are not limited after a page refresh",
                )],
                screenshot: None,
            },
            result(
                30,
                &[
                    Outcome::Fail(2, "The confirmation e-mail arrived after 9 minutes."),
                    Outcome::Pass,
                ],
            ),
            result(
                33,
                &[Outcome::Block(
                    2,
                    "The CSS deploy on staging removed focus outlines; cannot judge focus order.",
                )],
            ),
            result(
                12,
                &[Outcome::Skip(
                    "Covered by the automated coupon suite this sprint.",
                )],
            ),
        ],
    },
    SeedCycle {
        name: "Sprint 42 regression",
        description: "Full checkout regression for the 2.2 release, run on staging.",
        status: CycleStatus::Done,
        environment: "Staging",
        build: "2.2.0",
        started_days_ago: 16,
        length_days: 4,
        cases: REGRESSION,
        others_pass: true,
        results: &[
            result(
                2,
                &[
                    Outcome::Fail(4, "The field kept 100 after pressing Enter."),
                    Outcome::Pass,
                ],
            ),
            Planned {
                case: 13,
                attempts: &[Outcome::Fail(
                    3,
                    "After removing an item the order fell to R$ 142.00 and the coupon stayed applied.",
                )],
                defects: &[
                    (
                        LinkKind::JiraIssue,
                        "SHOP-1241",
                        "Coupon minimum is not re-checked after a cart change",
                    ),
                    (
                        LinkKind::Url,
                        "https://status.acme.example/incidents/2291",
                        "Customer report",
                    ),
                ],
                screenshot: None,
            },
            result(
                23,
                &[
                    Outcome::Fail(2, "The countdown started at 29:00 instead of 30:00."),
                    Outcome::Pass,
                ],
            ),
            Planned {
                case: 30,
                attempts: &[
                    Outcome::Pass,
                    Outcome::Fail(2, "The confirmation e-mail arrived after 7 minutes."),
                ],
                defects: &[(
                    LinkKind::JiraIssue,
                    "SHOP-1250",
                    "Confirmation e-mail delayed under load",
                )],
                screenshot: None,
            },
            result(
                17,
                &[
                    Outcome::Block(1, "The gateway sandbox answered 503 all afternoon."),
                    Outcome::Pass,
                ],
            ),
            result(
                34,
                &[Outcome::Skip(
                    "Screen reader checks moved to the accessibility audit.",
                )],
            ),
        ],
    },
    SeedCycle {
        name: "Release 2.3 smoke",
        description: "Critical paths on pre-production before the 2.3 release.",
        status: CycleStatus::InProgress,
        environment: "Pre-production",
        build: "2.3.0-rc.1",
        started_days_ago: 2,
        length_days: 2,
        cases: &[1, 2, 4, 7, 16, 17, 23, 24, 26, 29, 31, 32],
        others_pass: false,
        results: &[
            Planned {
                case: 1,
                attempts: &[Outcome::Pass],
                defects: &[],
                screenshot: Some(Screenshot {
                    filename: "order-confirmation.png",
                    step: None,
                    failing: false,
                }),
            },
            result(2, &[Outcome::Pass]),
            result(4, &[Outcome::Pass]),
            result(7, &[Outcome::Pass]),
            result(16, &[Outcome::Pass]),
            Planned {
                case: 23,
                attempts: &[Outcome::Fail(
                    2,
                    "The QR code rendered, but the countdown froze at 12:41 after switching tabs.",
                )],
                defects: &[(
                    LinkKind::JiraIssue,
                    "PAY-415",
                    "Pix countdown freezes when the tab is hidden",
                )],
                screenshot: Some(Screenshot {
                    filename: "pix-countdown-frozen.png",
                    step: Some(2),
                    failing: true,
                }),
            },
            result(24, &[Outcome::Partial(2)]),
            result(
                31,
                &[Outcome::Block(
                    1,
                    "No access to pre-production logs yet; requested in OPS-77.",
                )],
            ),
        ],
    },
];

/// Seeds the CHK cycles that do not exist yet.
pub(super) async fn seed(
    conn: &mut PgConnection,
    ctx: &mut SeedContext,
    storage: &dyn Storage,
) -> Result<()> {
    let mut report = SectionReport::new("test cycles");
    let workspace_id = ctx.workspace()?;
    let owner_id = ctx.user(DEMO_EMAIL)?;
    let lead_id = ctx.user("lead@qahub.dev")?;
    let testers = TESTERS
        .iter()
        .map(|email| ctx.user(email))
        .collect::<Result<Vec<_>>>()?;
    let project = db::projects::list(&mut *conn, workspace_id, None)
        .await?
        .into_iter()
        .find(|p| p.key == PROJECT_KEY)
        .context("project CHK must be seeded first")?;
    let today = OffsetDateTime::now_utc().date();
    let now = OffsetDateTime::now_utc();

    for cycle in &CYCLES {
        if db::test_cycles::find_id_by_name(&mut *conn, project.id, cycle.name)
            .await?
            .is_some()
        {
            report.unchanged += 1;
            continue;
        }

        let start_day = today - Duration::days(cycle.started_days_ago);
        let created_at = start_day.with_time(Time::from_hms(8, 30, 0)?).assume_utc();
        let fields = CycleFields {
            name: cycle.name.to_owned(),
            description: cycle.description.to_owned(),
            status: cycle.status,
            environment: cycle.environment.to_owned(),
            build: cycle.build.to_owned(),
            planned_start: Some(start_day),
            planned_end: Some(start_day + Duration::days(cycle.length_days)),
            owner_id: Some(lead_id),
        };
        let number = db::test_cycles::allocate_number(&mut *conn, project.id).await?;
        let (cycle_id, cycle_key) = db::test_cycles::insert(
            &mut *conn,
            project.id,
            &project.key,
            number,
            &fields,
            lead_id,
            Some(created_at),
        )
        .await?;

        let keys: Vec<String> = cycle
            .cases
            .iter()
            .map(|n| format!("{PROJECT_KEY}-T{n}"))
            .collect();
        let ids = db::test_cases::ids_by_key(&mut *conn, project.id, &keys).await?;
        let case_ids: Vec<Uuid> = keys
            .iter()
            .filter_map(|key| ids.get(key).copied())
            .collect();
        let numbers: HashMap<&str, i32> = keys
            .iter()
            .map(String::as_str)
            .zip(cycle.cases.iter().copied())
            .collect();
        db::test_executions::add_cases(&mut *conn, project.id, cycle_id, &case_ids, lead_id)
            .await?;
        let executions =
            db::test_executions::list(&mut *conn, cycle_id, &ExecutionFilter::default()).await?;

        for (index, execution) in executions.iter().enumerate() {
            let assignee = testers[index % testers.len()];
            db::test_executions::set_assignee(
                &mut *conn,
                cycle_id,
                &[execution.id],
                Some(assignee),
            )
            .await?;
            let number = numbers.get(execution.case_key.as_str()).copied();
            let planned = cycle.results.iter().find(|p| Some(p.case) == number);
            let attempts: &[Outcome] = match planned {
                Some(planned) => planned.attempts,
                None if cycle.others_pass => &[Outcome::Pass],
                None => &[],
            };
            if attempts.is_empty() {
                continue;
            }

            let step_count = db::test_cases::steps(&mut *conn, execution.case_id)
                .await?
                .len();
            // Spread the work over the cycle's days, mornings and afternoons.
            let index_i64 = i64::try_from(index)?;
            let day = index_i64 % cycle.length_days.max(1);
            let mut at = start_day.with_time(Time::from_hms(9, 0, 0)?).assume_utc()
                + Duration::days(day)
                + Duration::minutes((index_i64 * 47) % 420);
            let mut last_run = None;

            for (attempt, outcome) in (1..).zip(attempts) {
                at = at.min(now - Duration::minutes(5 + index_i64));
                let duration = i32::try_from(step_count * 75)? + (index as i32 % 4) * 30;
                let run_id = db::test_executions::insert_run(
                    &mut *conn,
                    execution.id,
                    attempt,
                    execution.case_version,
                    assignee,
                    Some(at - Duration::seconds(duration.into())),
                )
                .await?;
                let statuses =
                    record_steps(&mut *conn, run_id, step_count, *outcome, assignee).await?;
                let (status, comment) = match *outcome {
                    Outcome::Pass => (ExecutionStatus::Passed, ""),
                    Outcome::Fail(..) => (ExecutionStatus::Failed, ""),
                    Outcome::Block(_, actual) => (ExecutionStatus::Blocked, actual),
                    Outcome::Skip(reason) => (ExecutionStatus::Skipped, reason),
                    Outcome::Partial(_) => (ExecutionStatus::InProgress, ""),
                };
                let suggested = suggest_status(&statuses);
                let finished = status.is_final();
                db::test_executions::update_run(
                    &mut *conn,
                    run_id,
                    &RunResult {
                        status,
                        suggested_status: suggested,
                        status_overridden: finished && suggested.is_some_and(|s| s != status),
                        comment: comment.to_owned(),
                        duration_seconds: finished.then_some(duration),
                        executed_by: finished.then_some(assignee),
                        executed_at: finished.then_some(at),
                    },
                )
                .await?;
                last_run = Some((run_id, at));
                // A re-run happens the next working hours.
                at += Duration::hours(5);
            }
            db::test_executions::sync_summary(&mut *conn, execution.id).await?;

            if let Some(planned) = planned {
                if !planned.defects.is_empty() {
                    let links: Vec<Link> = planned
                        .defects
                        .iter()
                        .map(|(kind, reference, title)| Link {
                            kind: *kind,
                            reference: (*reference).to_owned(),
                            title: (*title).to_owned(),
                        })
                        .collect();
                    db::test_executions::replace_defects(&mut *conn, execution.id, &links).await?;
                }
                if let (Some(shot), Some((run_id, at))) = (planned.screenshot, last_run) {
                    let bytes = screenshot(shot.failing)?;
                    let key = ObjectKey::new_evidence(workspace_id);
                    let sha256 = hex::encode(Sha256::digest(&bytes));
                    let size = i64::try_from(bytes.len())?;
                    storage
                        .put(&key, Bytes::from(bytes), "image/png")
                        .await
                        .map_err(|e| anyhow!("storing seed evidence: {e}"))?;
                    db::evidence::insert(
                        &mut *conn,
                        NewEvidence {
                            workspace_id,
                            execution_id: execution.id,
                            run_id,
                            step_position: shot.step,
                            object_key: key.as_str(),
                            filename: shot.filename,
                            content_type: "image/png",
                            size_bytes: size,
                            sha256: &sha256,
                            uploaded_by: assignee,
                            at: Some(at),
                        },
                    )
                    .await?;
                }
            }
        }

        db::audit::record(
            &mut *conn,
            AuditEntry {
                workspace_id,
                actor_id: lead_id,
                action: "test_cycle.created",
                entity_type: "test_cycle",
                entity_id: cycle_id,
                metadata: json!({
                    "project_id": project.id,
                    "key": cycle_key,
                    "name": cycle.name,
                    "source": "seed",
                }),
            },
        )
        .await?;
        if cycle.status == CycleStatus::InProgress {
            record_recent_results(&mut *conn, workspace_id, cycle_id, &cycle_key, owner_id).await?;
        }
        report.created += 1;
    }

    ctx.report.push(report);
    Ok(())
}

/// Writes the step results an outcome implies and returns one status per
/// step, as the player would show them.
async fn record_steps(
    conn: &mut PgConnection,
    run_id: Uuid,
    step_count: usize,
    outcome: Outcome,
    actor_id: Uuid,
) -> Result<Vec<StepStatus>> {
    let mut statuses = vec![StepStatus::NotRun; step_count];
    let (stop, stop_status, actual) = match outcome {
        Outcome::Pass => (step_count + 1, StepStatus::Passed, ""),
        Outcome::Fail(step, actual) => {
            (step.clamp(1, step_count.max(1)), StepStatus::Failed, actual)
        }
        Outcome::Block(step, actual) => (
            step.clamp(1, step_count.max(1)),
            StepStatus::Blocked,
            actual,
        ),
        Outcome::Skip(_) => return Ok(statuses),
        Outcome::Partial(done) => (done.min(step_count) + 1, StepStatus::NotRun, ""),
    };
    for (index, slot) in statuses.iter_mut().enumerate() {
        let position = index + 1;
        let status = match position.cmp(&stop) {
            std::cmp::Ordering::Less => StepStatus::Passed,
            std::cmp::Ordering::Equal => stop_status,
            std::cmp::Ordering::Greater => StepStatus::NotRun,
        };
        if status == StepStatus::NotRun {
            continue;
        }
        let text = if position == stop { actual } else { "" };
        db::test_executions::upsert_step_result(
            &mut *conn,
            run_id,
            i32::try_from(position)?,
            status,
            text,
            actor_id,
        )
        .await?;
        *slot = status;
    }
    Ok(statuses)
}

/// Audit entries for the smoke cycle's latest results, so the dashboard's
/// activity feed shows test work rather than only the seed's imports.
async fn record_recent_results(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    cycle_id: Uuid,
    cycle_key: &str,
    fallback_actor: Uuid,
) -> Result<()> {
    let mut executions =
        db::test_executions::list(&mut *conn, cycle_id, &ExecutionFilter::default()).await?;
    executions.retain(|e| e.status.is_final());
    executions.sort_by_key(|e| e.executed_at);
    for execution in executions {
        db::audit::record(
            &mut *conn,
            AuditEntry {
                workspace_id,
                actor_id: execution.executed_by.unwrap_or(fallback_actor),
                action: "test_execution.result_recorded",
                entity_type: "test_execution",
                entity_id: execution.id,
                metadata: json!({
                    "cycle": cycle_key,
                    "case": execution.case_key,
                    "attempt": execution.attempts,
                    "status": execution.status,
                    "source": "seed",
                }),
            },
        )
        .await?;
    }
    Ok(())
}

/// A mock checkout screen: header, form fields, a summary panel and, for a
/// failure, a red error banner.
fn screenshot(failing: bool) -> Result<Vec<u8>> {
    const WIDTH: u32 = 480;
    const HEIGHT: u32 = 300;
    let mut canvas = Canvas::new(WIDTH, HEIGHT, [246, 247, 250]);
    canvas.fill(0, 0, WIDTH, 36, [33, 37, 52]);
    canvas.fill(16, 12, 72, 12, [130, 142, 235]);
    canvas.fill(380, 12, 84, 12, [80, 86, 110]);
    // Form on the left.
    for row in 0..4 {
        let y = 64 + row * 44;
        canvas.fill(24, y, 120, 8, [150, 155, 170]);
        canvas.fill(24, y + 14, 260, 20, [255, 255, 255]);
        canvas.fill(24, y + 34, 260, 1, [210, 214, 224]);
    }
    // Order summary on the right.
    canvas.fill(312, 56, 144, 184, [255, 255, 255]);
    for row in 0..5 {
        canvas.fill(324, 72 + row * 24, 80, 8, [170, 175, 190]);
        canvas.fill(420, 72 + row * 24, 24, 8, [120, 125, 140]);
    }
    canvas.fill(324, 204, 120, 24, [92, 107, 220]);
    if failing {
        canvas.fill(24, 248, 432, 32, [253, 228, 228]);
        canvas.fill(24, 248, 4, 32, [214, 54, 64]);
        canvas.fill(40, 260, 220, 8, [180, 40, 50]);
    } else {
        canvas.fill(24, 248, 432, 32, [222, 245, 232]);
        canvas.fill(24, 248, 4, 32, [40, 160, 100]);
        canvas.fill(40, 260, 180, 8, [30, 120, 80]);
    }
    canvas.to_png()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::evidence::{EvidenceKind, sniff};

    #[test]
    fn planned_results_only_name_cases_in_the_cycle() {
        for cycle in &CYCLES {
            for planned in cycle.results {
                assert!(
                    cycle.cases.contains(&planned.case),
                    "{}: case {} is not in the cycle",
                    cycle.name,
                    planned.case
                );
                assert!(!planned.attempts.is_empty());
                // Only the last attempt may be unfinished.
                let (_, earlier) = planned.attempts.split_last().unwrap();
                assert!(earlier.iter().all(|o| !matches!(o, Outcome::Partial(_))));
            }
        }
    }

    #[test]
    fn screenshots_are_valid_png() {
        assert_eq!(sniff(&screenshot(true).unwrap()), Some(EvidenceKind::Png));
        assert_eq!(sniff(&screenshot(false).unwrap()), Some(EvidenceKind::Png));
    }
}
