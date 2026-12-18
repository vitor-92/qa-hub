//! Test cycles and executions: keys, pinned case versions, step results and
//! the suggested status, re-runs, removal, bulk changes and who may do what.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use axum::http::StatusCode;
use common::{Library, PNG, TestApp, TestUser, three_step_case};
use serde_json::{Value, json};
use sqlx::PgPool;

fn uuid_of_nothing() -> &'static str {
    "00000000-0000-7000-8000-000000000000"
}

struct Setup {
    app: TestApp,
    owner: TestUser,
    lib: Library,
    cycle: String,
    executions: Vec<String>,
    case_ids: Vec<String>,
}

/// A CHK project with `cases` three-step cases, all in cycle CHK-C1.
async fn setup(db: PgPool, cases: usize) -> Setup {
    let app = TestApp::new(db);
    let owner = app.register("Olga Owner").await;
    let lib = app.library(&owner, "CHK").await;
    let mut case_ids = Vec::new();
    for i in 0..cases {
        let case = app
            .create_case(&owner, &lib, three_step_case(&format!("Checkout {i}")))
            .await;
        case_ids.push(case["id"].as_str().unwrap().to_owned());
    }
    let cycle = app.create_cycle(&owner, &lib, "Sprint 43 regression").await;
    let ids: Vec<&str> = case_ids.iter().map(String::as_str).collect();
    let executions = if ids.is_empty() {
        Vec::new()
    } else {
        app.add_to_cycle(&owner, &lib, &cycle, &ids).await
    };
    Setup {
        app,
        owner,
        lib,
        cycle,
        executions,
        case_ids,
    }
}

impl Setup {
    fn execution(&self, index: usize) -> String {
        self.lib
            .path(&format!("/executions/{}", self.executions[index]))
    }

    async fn member(&self, name: &str, role: &str) -> TestUser {
        let user = self.app.register(name).await;
        self.app.add_member(&self.owner, &user, role).await;
        user
    }
}

#[sqlx::test]
async fn cycles_get_keys_and_their_cases_once(db: PgPool) {
    let s = setup(db, 2).await;
    assert_eq!(s.cycle, "CHK-C1");
    let second = s.app.create_cycle(&s.owner, &s.lib, "Smoke").await;
    assert_eq!(second, "CHK-C2");

    let again = s
        .app
        .post(
            &s.lib.path("/cycles/CHK-C1/executions"),
            json!({ "case_ids": s.case_ids }),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.body, json!({ "added": 0, "already_in_cycle": 2 }));

    let cycle = s
        .app
        .get(&s.lib.path("/cycles/CHK-C1"), Some(&s.owner.cookie))
        .await;
    assert_eq!(cycle.status, StatusCode::OK, "{}", cycle.body);
    assert_eq!(cycle.body["status"], "planned");
    assert_eq!(cycle.body["total"], 2);
    assert_eq!(cycle.body["counts"]["not_run"], 2);
    assert_eq!(cycle.body["environment"], "staging");
    assert_eq!(cycle.body["owner"]["name"], "Olga Owner");
    // The same cycle by id.
    let by_id = s
        .app
        .get(
            &s.lib
                .path(&format!("/cycles/{}", cycle.body["id"].as_str().unwrap())),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(by_id.body["key"], "CHK-C1");

    let list = s
        .app
        .get(&s.lib.path("/cycles?q=smoke"), Some(&s.owner.cookie))
        .await;
    assert_eq!(list.body.as_array().unwrap().len(), 1);
    assert_eq!(list.body[0]["key"], "CHK-C2");
    assert!(
        s.app
            .audit_actions()
            .await
            .contains(&"test_cycle.cases_added".to_owned())
    );
}

#[sqlx::test]
async fn invalid_cycles_are_rejected(db: PgPool) {
    let s = setup(db, 0).await;
    for body in [
        json!({ "name": "  " }),
        json!({ "name": "Dates", "planned_start": "2026-12-10", "planned_end": "2026-12-01" }),
        json!({ "name": "Dates", "planned_start": "10/12/2026" }),
    ] {
        let response = s
            .app
            .post(&s.lib.path("/cycles"), body.clone(), Some(&s.owner.cookie))
            .await;
        assert_eq!(
            response.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{body} -> {}",
            response.body
        );
    }
}

#[sqlx::test]
async fn cases_are_added_by_folder_with_or_without_subfolders(db: PgPool) {
    let app = TestApp::new(db);
    let owner = app.register("Olga Owner").await;
    let lib = app.library(&owner, "CHK").await;
    let payment = app.create_folder(&owner, &lib, "Payment", None).await;
    let pix = app.create_folder(&owner, &lib, "Pix", Some(&payment)).await;
    for (title, folder) in [
        ("Card", Some(&payment)),
        ("QR code", Some(&pix)),
        ("Cart", None),
    ] {
        let mut body = three_step_case(title);
        body["folder_id"] = json!(folder);
        app.create_case(&owner, &lib, body).await;
    }

    let cycle = app.create_cycle(&owner, &lib, "Payments").await;
    let path = lib.path(&format!("/cycles/{cycle}/executions"));
    let shallow = app
        .post(
            &path,
            json!({ "filter": { "folder_id": payment, "include_subfolders": false } }),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(shallow.body["added"], 1, "{}", shallow.body);
    let deep = app
        .post(
            &path,
            json!({ "filter": { "folder_id": payment } }),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(deep.body, json!({ "added": 1, "already_in_cycle": 1 }));
    let root = app
        .post(
            &path,
            json!({ "filter": { "folder_id": "root", "q": "cart" } }),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(root.body["added"], 1);

    let both = app
        .post(
            &path,
            json!({ "case_ids": [uuid_of_nothing()], "filter": {} }),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(both.status, StatusCode::UNPROCESSABLE_ENTITY);
    let none = app.post(&path, json!({}), Some(&owner.cookie)).await;
    assert_eq!(none.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test]
async fn executions_pin_the_case_version_until_refreshed(db: PgPool) {
    let s = setup(db, 1).await;
    let edited = s
        .app
        .patch(
            &s.lib.path("/cases/CHK-T1"),
            json!({
                "version": 1,
                "title": "Checkout with Pix",
                "steps": [{ "action": "Only step", "expected_result": "Done" }]
            }),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.body);

    // Start the run on version 1: one step recorded.
    let started = s
        .app
        .record_step(&s.owner, &s.lib, &s.executions[0], 2, "passed")
        .await;
    assert_eq!(started.status, StatusCode::OK, "{}", started.body);
    assert_eq!(started.body["case_version"], 1);
    assert_eq!(started.body["latest_case_version"], 2);
    assert_eq!(started.body["case"]["title"], "Checkout 0");
    assert_eq!(started.body["case"]["steps"].as_array().unwrap().len(), 3);
    assert_eq!(started.body["run"]["case_version"], 1);

    let refreshed = s
        .app
        .post(
            &format!("{}/refresh", s.execution(0)),
            json!({}),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.body);
    assert_eq!(refreshed.body["case_version"], 2);
    assert_eq!(refreshed.body["case"]["title"], "Checkout with Pix");
    assert_eq!(refreshed.body["case"]["steps"].as_array().unwrap().len(), 1);
    // The open attempt moved too and lost the results of the old steps.
    assert_eq!(refreshed.body["run"]["case_version"], 2);
    assert_eq!(
        refreshed.body["run"]["step_results"],
        json!([{ "position": 1, "status": "not_run", "actual_result": "" }]),
        "{}",
        refreshed.body
    );
    // A step that no longer exists cannot be recorded.
    let gone = s
        .app
        .record_step(&s.owner, &s.lib, &s.executions[0], 3, "passed")
        .await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn a_finished_attempt_keeps_its_version_after_a_refresh(db: PgPool) {
    let s = setup(db, 1).await;
    let done = s
        .app
        .record_result(&s.owner, &s.lib, &s.executions[0], "passed")
        .await;
    assert_eq!(done.status, StatusCode::OK, "{}", done.body);
    s.app
        .patch(
            &s.lib.path("/cases/CHK-T1"),
            json!({ "version": 1, "title": "Checkout v2" }),
            Some(&s.owner.cookie),
        )
        .await;

    let refreshed = s
        .app
        .post(
            &format!("{}/refresh", s.execution(0)),
            json!({}),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(refreshed.body["case_version"], 2);
    assert_eq!(refreshed.body["run"]["case_version"], 1);
    assert_eq!(refreshed.body["status"], "passed");

    let rerun = s.app.rerun(&s.owner, &s.lib, &s.executions[0]).await;
    assert_eq!(rerun.body["run"]["case_version"], 2);
}

#[sqlx::test]
async fn step_results_suggest_the_overall_status(db: PgPool) {
    let s = setup(db, 1).await;
    let id = &s.executions[0];

    let first = s.app.record_step(&s.owner, &s.lib, id, 1, "passed").await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    assert_eq!(first.body["status"], "in_progress");
    assert_eq!(first.body["run"]["attempt"], 1);
    assert_eq!(first.body["run"]["suggested_status"], "in_progress");

    let failed = s
        .app
        .put(
            &s.lib.path(&format!("/executions/{id}/steps/2")),
            json!({ "status": "failed", "actual_result": "No QR code" }),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(failed.body["run"]["suggested_status"], "failed");
    assert_eq!(
        failed.body["run"]["step_results"][1],
        json!({ "position": 2, "status": "failed", "actual_result": "No QR code" })
    );
    // Recording steps never sets the overall status by itself.
    assert_eq!(failed.body["status"], "in_progress");

    let blocked = s.app.record_step(&s.owner, &s.lib, id, 3, "blocked").await;
    assert_eq!(
        blocked.body["run"]["suggested_status"], "failed",
        "a failure outranks a block"
    );

    // Accepting the suggestion is not an override.
    let accepted = s.app.record_result(&s.owner, &s.lib, id, "failed").await;
    assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.body);
    assert_eq!(accepted.body["status"], "failed");
    assert_eq!(accepted.body["run"]["status_overridden"], false);
    assert!(accepted.body["executed_by"]["name"].is_string());
    assert!(accepted.body["executed_at"].is_string());

    // Choosing something else is, and it is recorded.
    let overridden = s
        .app
        .patch(
            &s.lib.path(&format!("/executions/{id}/result")),
            json!({ "status": "passed", "comment": "Known staging issue", "duration_seconds": 300 }),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(overridden.body["status"], "passed");
    assert_eq!(overridden.body["run"]["suggested_status"], "failed");
    assert_eq!(overridden.body["run"]["status_overridden"], true);
    assert_eq!(overridden.body["run"]["comment"], "Known staging issue");
    assert_eq!(overridden.body["run"]["duration_seconds"], 300);

    let not_run = s.app.record_result(&s.owner, &s.lib, id, "not_run").await;
    assert_eq!(not_run.status, StatusCode::UNPROCESSABLE_ENTITY);

    // The first result moved the cycle out of planning.
    let cycle = s
        .app
        .get(&s.lib.path("/cycles/CHK-C1"), Some(&s.owner.cookie))
        .await;
    assert_eq!(cycle.body["status"], "in_progress");
    assert_eq!(cycle.body["counts"]["passed"], 1);
    let actions = s.app.audit_actions().await;
    assert!(actions.contains(&"test_execution.result_recorded".to_owned()));
    assert!(actions.contains(&"test_execution.step_recorded".to_owned()));
}

#[sqlx::test]
async fn all_steps_passed_suggests_passed(db: PgPool) {
    let s = setup(db, 1).await;
    let id = &s.executions[0];
    for position in 1..=3 {
        s.app
            .record_step(&s.owner, &s.lib, id, position, "passed")
            .await;
    }
    let detail = s.app.get(&s.execution(0), Some(&s.owner.cookie)).await;
    assert_eq!(detail.body["run"]["suggested_status"], "passed");
    let blocked = s.app.record_step(&s.owner, &s.lib, id, 2, "blocked").await;
    assert_eq!(blocked.body["run"]["suggested_status"], "blocked");
}

#[sqlx::test]
async fn re_runs_keep_the_history(db: PgPool) {
    let s = setup(db, 1).await;
    let id = &s.executions[0];

    let early = s.app.rerun(&s.owner, &s.lib, id).await;
    assert_eq!(early.status, StatusCode::CREATED, "first attempt can start");
    let again = s.app.rerun(&s.owner, &s.lib, id).await;
    assert_eq!(
        again.status,
        StatusCode::CONFLICT,
        "attempt 1 has no result"
    );

    s.app.record_step(&s.owner, &s.lib, id, 2, "failed").await;
    s.app.record_result(&s.owner, &s.lib, id, "failed").await;
    let second = s.app.rerun(&s.owner, &s.lib, id).await;
    assert_eq!(second.status, StatusCode::CREATED, "{}", second.body);
    assert_eq!(second.body["attempts"], 2);
    assert_eq!(second.body["status"], "in_progress");
    assert_eq!(second.body["run"]["attempt"], 2);
    let fresh = second.body["run"]["step_results"].as_array().unwrap();
    assert_eq!(fresh.len(), 3);
    assert!(fresh.iter().all(|step| step["status"] == "not_run"));

    let passed = s.app.record_result(&s.owner, &s.lib, id, "passed").await;
    assert_eq!(passed.body["status"], "passed");
    let history = passed.body["history"].as_array().unwrap();
    let statuses: Vec<(i64, &str)> = history
        .iter()
        .map(|run| {
            (
                run["attempt"].as_i64().unwrap(),
                run["status"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(statuses, [(2, "passed"), (1, "failed")]);
    assert_eq!(history[1]["suggested_status"], "failed");

    // The cycle counts the latest attempt only.
    let cycle = s
        .app
        .get(&s.lib.path("/cycles/CHK-C1"), Some(&s.owner.cookie))
        .await;
    assert_eq!(cycle.body["counts"]["passed"], 1);
    assert_eq!(cycle.body["counts"]["failed"], 0);
    assert_eq!(cycle.body["pass_rate"], 1.0);
}

#[sqlx::test]
async fn removing_an_executed_case_needs_confirmation(db: PgPool) {
    let s = setup(db, 2).await;
    let fresh = s.app.delete(&s.execution(0), Some(&s.owner.cookie)).await;
    assert_eq!(fresh.status, StatusCode::NO_CONTENT);

    s.app
        .record_result(&s.owner, &s.lib, &s.executions[1], "failed")
        .await;
    let refused = s.app.delete(&s.execution(1), Some(&s.owner.cookie)).await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    assert_eq!(refused.error_code(), "execution_has_results");
    let forced = s
        .app
        .delete(
            &format!("{}?force=true", s.execution(1)),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(forced.status, StatusCode::NO_CONTENT);
    let left = s.app.execution_ids(&s.owner, &s.lib, &s.cycle).await;
    assert!(left.is_empty());
}

#[sqlx::test]
async fn the_player_links_neighbours_and_defects(db: PgPool) {
    let s = setup(db, 3).await;
    let middle = s.app.get(&s.execution(1), Some(&s.owner.cookie)).await;
    assert_eq!(middle.status, StatusCode::OK, "{}", middle.body);
    assert_eq!(middle.body["position"], 2);
    assert_eq!(middle.body["cycle_size"], 3);
    assert_eq!(middle.body["previous_id"], s.executions[0].as_str());
    assert_eq!(middle.body["next_id"], s.executions[2].as_str());
    assert_eq!(middle.body["cycle"]["key"], "CHK-C1");
    assert_eq!(middle.body["case"]["preconditions"], "A product in stock");
    assert!(middle.body["run"].is_null());

    let defects = s
        .app
        .put(
            &format!("{}/defects", s.execution(1)),
            json!({ "defects": [
                { "kind": "jira_issue", "ref": " pay-415 ", "title": "Countdown freezes" },
                { "kind": "url", "ref": "https://bugs.example.com/1" },
                { "kind": "jira_issue", "ref": "PAY-415" }
            ] }),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(defects.status, StatusCode::OK, "{}", defects.body);
    let refs: Vec<&str> = defects.body["defects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["ref"].as_str().unwrap())
        .collect();
    assert_eq!(refs, ["PAY-415", "https://bugs.example.com/1"]);

    let bad = s
        .app
        .put(
            &format!("{}/defects", s.execution(1)),
            json!({ "defects": [{ "kind": "url", "ref": "javascript:alert(1)" }] }),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);

    let list = s
        .app
        .get(
            &s.lib.path("/cycles/CHK-C1/executions"),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(list.body[1]["defects"][0]["ref"], "PAY-415");
}

#[sqlx::test]
async fn the_bug_report_describes_the_failure(db: PgPool) {
    let s = setup(db, 1).await;
    let id = &s.executions[0];
    s.app.record_step(&s.owner, &s.lib, id, 1, "passed").await;
    s.app
        .put(
            &s.lib.path(&format!("/executions/{id}/steps/2")),
            json!({ "status": "failed", "actual_result": "The QR code never appears" }),
            Some(&s.owner.cookie),
        )
        .await;
    s.app.record_result(&s.owner, &s.lib, id, "failed").await;

    let report = s
        .app
        .get(
            &format!("{}/bug-report", s.execution(0)),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(report.status, StatusCode::OK, "{}", report.body);
    let title = report.body["report"]["title"].as_str().unwrap();
    assert!(title.starts_with("[CHK-T1] Checkout 0"), "{title}");
    assert!(title.contains("step 2 failed"), "{title}");
    assert_eq!(
        report.body["report"]["cycle"],
        "Sprint 43 regression (CHK-C1)"
    );
    assert_eq!(
        report.body["report"]["steps"][1]["actual"],
        "The QR code never appears"
    );
    assert_eq!(report.body["report"]["steps"][2]["status"], "not_run");
    let markdown = report.body["markdown"].as_str().unwrap();
    assert!(markdown.contains("The QR code never appears"));
    assert!(markdown.contains("| Environment | staging |"), "{markdown}");
}

#[sqlx::test]
async fn bulk_changes_need_the_matching_permission(db: PgPool) {
    let s = setup(db, 3).await;
    let tester = s.member("Theo Tester", "tester").await;
    let lead = s.member("Lena Lead", "lead").await;
    let path = s.lib.path("/cycles/CHK-C1/executions/bulk");

    let assign = json!({ "execution_ids": s.executions, "assignee_id": tester.id });
    let forbidden = s
        .app
        .post(&path, assign.clone(), Some(&tester.cookie))
        .await;
    assert_eq!(forbidden.status, StatusCode::FORBIDDEN);
    let assigned = s.app.post(&path, assign, Some(&lead.cookie)).await;
    assert_eq!(assigned.status, StatusCode::OK, "{}", assigned.body);
    assert_eq!(assigned.body["updated"], 3);

    let status = json!({ "execution_ids": &s.executions[..2], "status": "skipped" });
    let skipped = s.app.post(&path, status, Some(&tester.cookie)).await;
    assert_eq!(skipped.status, StatusCode::OK, "{}", skipped.body);

    let mine = s
        .app
        .get(
            &s.lib.path(&format!(
                "/cycles/CHK-C1/executions?assignee={}&status=skipped",
                tester.id
            )),
            Some(&tester.cookie),
        )
        .await;
    assert_eq!(mine.body.as_array().unwrap().len(), 2, "{}", mine.body);
    assert_eq!(mine.body[0]["assignee"]["name"], "Theo Tester");

    let open = json!({ "execution_ids": s.executions, "status": "in_progress" });
    let refused = s.app.post(&path, open, Some(&lead.cookie)).await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);

    // An assignee must be a member of the workspace.
    let outsider = s.app.register("Otto Outsider").await;
    let stranger = json!({ "execution_ids": s.executions, "assignee_id": outsider.id });
    let rejected = s.app.post(&path, stranger, Some(&lead.cookie)).await;
    assert_eq!(rejected.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test]
async fn testers_execute_but_do_not_plan_cycles(db: PgPool) {
    let s = setup(db, 1).await;
    let tester = s.member("Theo Tester", "tester").await;

    let create = s
        .app
        .post(
            &s.lib.path("/cycles"),
            json!({ "name": "Mine" }),
            Some(&tester.cookie),
        )
        .await;
    assert_eq!(create.status, StatusCode::FORBIDDEN);
    let add = s
        .app
        .post(
            &s.lib.path("/cycles/CHK-C1/executions"),
            json!({ "case_ids": s.case_ids }),
            Some(&tester.cookie),
        )
        .await;
    assert_eq!(add.status, StatusCode::FORBIDDEN);
    let edit = s
        .app
        .patch(
            &s.lib.path("/cycles/CHK-C1"),
            json!({ "name": "Renamed" }),
            Some(&tester.cookie),
        )
        .await;
    assert_eq!(edit.status, StatusCode::FORBIDDEN);
    let remove = s.app.delete(&s.execution(0), Some(&tester.cookie)).await;
    assert_eq!(remove.status, StatusCode::FORBIDDEN);
    let archive = s
        .app
        .post(
            &s.lib.path("/cycles/CHK-C1/archive"),
            json!({}),
            Some(&tester.cookie),
        )
        .await;
    assert_eq!(archive.status, StatusCode::FORBIDDEN);
    let assign = s
        .app
        .patch(
            &s.execution(0),
            json!({ "assignee_id": tester.id }),
            Some(&tester.cookie),
        )
        .await;
    assert_eq!(assign.status, StatusCode::FORBIDDEN);
    let bulk_assign = s
        .app
        .post(
            &s.lib.path("/cycles/CHK-C1/executions/bulk"),
            json!({ "execution_ids": s.executions, "assignee_id": tester.id }),
            Some(&tester.cookie),
        )
        .await;
    assert_eq!(bulk_assign.status, StatusCode::FORBIDDEN);
    let refresh = s
        .app
        .post(
            &format!("{}/refresh", s.execution(0)),
            json!({}),
            Some(&tester.cookie),
        )
        .await;
    assert_eq!(refresh.status, StatusCode::FORBIDDEN);

    let step = s
        .app
        .record_step(&tester, &s.lib, &s.executions[0], 1, "passed")
        .await;
    assert_eq!(step.status, StatusCode::OK, "{}", step.body);
    let result = s
        .app
        .record_result(&tester, &s.lib, &s.executions[0], "passed")
        .await;
    assert_eq!(result.status, StatusCode::OK);
    assert_eq!(result.body["executed_by"]["name"], "Theo Tester");
}

#[sqlx::test]
async fn leads_plan_cycles(db: PgPool) {
    let s = setup(db, 1).await;
    let lead = s.member("Lena Lead", "lead").await;
    let created = s
        .app
        .post(
            &s.lib.path("/cycles"),
            json!({ "name": "Lead's cycle", "planned_start": "2026-12-01", "planned_end": "2026-12-05" }),
            Some(&lead.cookie),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    assert_eq!(created.body["planned_start"], "2026-12-01");
    assert_eq!(created.body["owner"]["name"], "Lena Lead");

    let done = s
        .app
        .patch(
            &s.lib.path("/cycles/CHK-C2"),
            json!({ "status": "done", "planned_end": null }),
            Some(&lead.cookie),
        )
        .await;
    assert_eq!(done.status, StatusCode::OK, "{}", done.body);
    assert_eq!(done.body["status"], "done");
    assert!(done.body["planned_end"].is_null());
    assert!(
        s.app
            .audit_actions()
            .await
            .contains(&"test_cycle.status_changed".to_owned())
    );
}

#[sqlx::test]
async fn a_cycle_stays_editable_after_its_owner_leaves(db: PgPool) {
    let s = setup(db, 0).await;
    let lead = s.member("Lena Lead", "lead").await;
    let created = s
        .app
        .post(
            &s.lib.path("/cycles"),
            json!({ "name": "Lead's cycle" }),
            Some(&lead.cookie),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let removed = s
        .app
        .delete(
            &format!("/v1/workspaces/{}/members/{}", s.lib.workspace_id, lead.id),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT, "{}", removed.body);

    let renamed = s
        .app
        .patch(
            &s.lib.path("/cycles/CHK-C2"),
            json!({ "name": "Renamed" }),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(renamed.status, StatusCode::OK, "{}", renamed.body);
    // Handing it to someone outside the workspace is still refused.
    let stranger = s.app.register("Sam Stranger").await;
    let handed = s
        .app
        .patch(
            &s.lib.path("/cycles/CHK-C2"),
            json!({ "owner_id": stranger.id }),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(handed.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test]
async fn viewers_read_but_do_not_execute(db: PgPool) {
    let s = setup(db, 1).await;
    let viewer = s.member("Vera Viewer", "viewer").await;

    let cycle = s
        .app
        .get(&s.lib.path("/cycles/CHK-C1"), Some(&viewer.cookie))
        .await;
    assert_eq!(cycle.status, StatusCode::OK);
    let detail = s.app.get(&s.execution(0), Some(&viewer.cookie)).await;
    assert_eq!(detail.status, StatusCode::OK);

    let step = s
        .app
        .record_step(&viewer, &s.lib, &s.executions[0], 1, "passed")
        .await;
    assert_eq!(step.status, StatusCode::FORBIDDEN);
    let result = s
        .app
        .record_result(&viewer, &s.lib, &s.executions[0], "passed")
        .await;
    assert_eq!(result.status, StatusCode::FORBIDDEN);
    let rerun = s.app.rerun(&viewer, &s.lib, &s.executions[0]).await;
    assert_eq!(rerun.status, StatusCode::FORBIDDEN);
    let defects = s
        .app
        .put(
            &format!("{}/defects", s.execution(0)),
            json!({ "defects": [{ "kind": "jira_issue", "ref": "PAY-1" }] }),
            Some(&viewer.cookie),
        )
        .await;
    assert_eq!(defects.status, StatusCode::FORBIDDEN);
    let bulk_status = s
        .app
        .post(
            &s.lib.path("/cycles/CHK-C1/executions/bulk"),
            json!({ "execution_ids": s.executions, "status": "passed" }),
            Some(&viewer.cookie),
        )
        .await;
    assert_eq!(bulk_status.status, StatusCode::FORBIDDEN);
    let upload = s
        .app
        .upload(
            &format!("{}/evidence", s.execution(0)),
            "shot.png",
            PNG,
            None,
            Some(&viewer.cookie),
        )
        .await;
    assert_eq!(upload.status, StatusCode::FORBIDDEN);
    let edit = s
        .app
        .patch(
            &s.lib.path("/cycles/CHK-C1"),
            json!({ "name": "Renamed" }),
            Some(&viewer.cookie),
        )
        .await;
    assert_eq!(edit.status, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn non_members_get_404(db: PgPool) {
    let s = setup(db, 1).await;
    let stranger = s.app.register("Sam Stranger").await;
    for path in [
        s.lib.path("/cycles"),
        s.lib.path("/cycles/CHK-C1"),
        s.lib.path("/cycles/CHK-C1/executions"),
        s.execution(0),
        format!("{}/bug-report", s.execution(0)),
    ] {
        let response = s.app.get(&path, Some(&stranger.cookie)).await;
        assert_eq!(response.status, StatusCode::NOT_FOUND, "{path}");
    }
    let step = s
        .app
        .record_step(&stranger, &s.lib, &s.executions[0], 1, "passed")
        .await;
    assert_eq!(step.status, StatusCode::NOT_FOUND);
    let execution = s.execution(0);
    let writes = [
        ("POST", s.lib.path("/cycles"), json!({ "name": "Mine" })),
        (
            "PATCH",
            s.lib.path("/cycles/CHK-C1"),
            json!({ "name": "Mine" }),
        ),
        ("POST", s.lib.path("/cycles/CHK-C1/archive"), json!({})),
        (
            "POST",
            s.lib.path("/cycles/CHK-C1/executions"),
            json!({ "case_ids": s.case_ids }),
        ),
        (
            "POST",
            s.lib.path("/cycles/CHK-C1/executions/bulk"),
            json!({ "execution_ids": s.executions, "status": "passed" }),
        ),
        ("PATCH", execution.clone(), json!({ "assignee_id": null })),
        (
            "PATCH",
            format!("{execution}/result"),
            json!({ "status": "passed" }),
        ),
        (
            "PUT",
            format!("{execution}/defects"),
            json!({ "defects": [] }),
        ),
        ("POST", format!("{execution}/runs"), json!({})),
        ("POST", format!("{execution}/refresh"), json!({})),
    ];
    for (method, path, body) in writes {
        let cookie = Some(stranger.cookie.as_str());
        let response = match method {
            "POST" => s.app.post(&path, body, cookie).await,
            "PATCH" => s.app.patch(&path, body, cookie).await,
            _ => s.app.put(&path, body, cookie).await,
        };
        assert_eq!(response.status, StatusCode::NOT_FOUND, "{method} {path}");
    }
    let remove = s.app.delete(&execution, Some(&stranger.cookie)).await;
    assert_eq!(remove.status, StatusCode::NOT_FOUND);
    let upload = s
        .app
        .upload(
            &format!("{execution}/evidence"),
            "shot.png",
            PNG,
            None,
            Some(&stranger.cookie),
        )
        .await;
    assert_eq!(upload.status, StatusCode::NOT_FOUND);

    // An execution id from another project is not found under this one.
    let other = s.app.library(&s.owner, "MOB").await;
    let elsewhere = s
        .app
        .get(
            &other.path(&format!("/executions/{}", s.executions[0])),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(elsewhere.status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn archived_cycles_are_read_only(db: PgPool) {
    let s = setup(db, 1).await;
    let archived = s
        .app
        .post(
            &s.lib.path("/cycles/CHK-C1/archive"),
            json!({}),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(archived.status, StatusCode::OK, "{}", archived.body);
    assert!(archived.body["archived_at"].is_string());

    let step = s
        .app
        .record_step(&s.owner, &s.lib, &s.executions[0], 1, "passed")
        .await;
    assert_eq!(step.status, StatusCode::CONFLICT);
    let listed = s
        .app
        .get(&s.lib.path("/cycles"), Some(&s.owner.cookie))
        .await;
    assert_eq!(listed.body, json!([]));
    let with_archived = s
        .app
        .get(&s.lib.path("/cycles?archived=true"), Some(&s.owner.cookie))
        .await;
    assert_eq!(with_archived.body.as_array().unwrap().len(), 1);

    let restored = s
        .app
        .post(
            &s.lib.path("/cycles/CHK-C1/restore"),
            json!({}),
            Some(&s.owner.cookie),
        )
        .await;
    assert!(restored.body["archived_at"].is_null());
    let step = s
        .app
        .record_step(&s.owner, &s.lib, &s.executions[0], 1, "passed")
        .await;
    assert_eq!(step.status, StatusCode::OK);
}

#[sqlx::test]
async fn assignees_must_be_members(db: PgPool) {
    let s = setup(db, 1).await;
    let tester = s.member("Theo Tester", "tester").await;
    let assigned = s
        .app
        .patch(
            &s.execution(0),
            json!({ "assignee_id": tester.id }),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(assigned.status, StatusCode::OK, "{}", assigned.body);
    assert_eq!(assigned.body["assignee"]["name"], "Theo Tester");

    let outsider = s.app.register("Otto Outsider").await;
    let refused = s
        .app
        .patch(
            &s.execution(0),
            json!({ "assignee_id": outsider.id }),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);

    let cleared: Value = s
        .app
        .patch(
            &s.execution(0),
            json!({ "assignee_id": null }),
            Some(&s.owner.cookie),
        )
        .await
        .body;
    assert!(cleared["assignee"].is_null());
}
