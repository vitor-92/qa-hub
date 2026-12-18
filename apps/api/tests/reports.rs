//! Reports: cycle breakdowns and exports, project trend, requirement
//! coverage, flaky cases and the dashboard numbers.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use axum::http::StatusCode;
use common::{Library, TestApp, TestUser, three_step_case};
use serde_json::{Value, json};
use sqlx::PgPool;

struct Setup {
    app: TestApp,
    owner: TestUser,
    lib: Library,
    executions: Vec<String>,
}

/// CHK with four cases in CHK-C1: `titles` and `links` per case.
async fn setup(db: PgPool, cases: &[(&str, &str, Value)]) -> Setup {
    let app = TestApp::new(db);
    let owner = app.register("Olga Owner").await;
    let lib = app.library(&owner, "CHK").await;
    let mut ids = Vec::new();
    for (title, priority, links) in cases {
        let mut body = three_step_case(title);
        body["priority"] = json!(priority);
        body["links"] = links.clone();
        let case = app.create_case(&owner, &lib, body).await;
        ids.push(case["id"].as_str().unwrap().to_owned());
    }
    let cycle = app.create_cycle(&owner, &lib, "Sprint 43 regression").await;
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let executions = app.add_to_cycle(&owner, &lib, &cycle, &ids).await;
    Setup {
        app,
        owner,
        lib,
        executions,
    }
}

fn jira(key: &str) -> Value {
    json!([{ "kind": "jira_issue", "ref": key, "title": format!("Story {key}") }])
}

impl Setup {
    async fn result(&self, index: usize, status: &str) {
        let response = self
            .app
            .record_result(&self.owner, &self.lib, &self.executions[index], status)
            .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.body);
    }

    async fn rerun(&self, index: usize) {
        let response = self
            .app
            .rerun(&self.owner, &self.lib, &self.executions[index])
            .await;
        assert_eq!(response.status, StatusCode::CREATED, "{}", response.body);
    }

    async fn get(&self, rest: &str) -> common::TestResponse {
        self.app
            .get(&self.lib.path(rest), Some(&self.owner.cookie))
            .await
    }
}

fn four_cases() -> Vec<(&'static str, &'static str, Value)> {
    vec![
        ("Pay with Pix", "critical", jira("PAY-1")),
        ("Pay with card", "high", jira("PAY-2")),
        ("Apply coupon", "high", jira("PAY-3")),
        ("=HYPERLINK(\"http://evil\")", "low", json!([])),
    ]
}

#[sqlx::test]
async fn the_cycle_report_adds_up(db: PgPool) {
    let s = setup(db, &four_cases()).await;
    let tester = s.app.register("Theo Tester").await;
    s.app.add_member(&s.owner, &tester, "tester").await;
    s.app
        .patch(
            &s.lib.path(&format!("/executions/{}", s.executions[0])),
            json!({ "assignee_id": tester.id }),
            Some(&s.owner.cookie),
        )
        .await;
    s.result(0, "passed").await;
    s.result(1, "failed").await;
    s.result(2, "blocked").await;
    s.app
        .put(
            &s.lib
                .path(&format!("/executions/{}/defects", s.executions[1])),
            json!({ "defects": [{ "kind": "jira_issue", "ref": "PAY-99" }] }),
            Some(&s.owner.cookie),
        )
        .await;

    let report = s.get("/cycles/CHK-C1/report").await;
    assert_eq!(report.status, StatusCode::OK, "{}", report.body);
    let cycle = &report.body["cycle"];
    assert_eq!(cycle["total"], 4);
    assert_eq!(
        cycle["counts"],
        json!({ "not_run": 1, "in_progress": 0, "passed": 1, "failed": 1, "blocked": 1, "skipped": 0 })
    );
    // Pass rate over executed (passed, failed, blocked); progress over all.
    let pass_rate = cycle["pass_rate"].as_f64().unwrap();
    assert!((pass_rate - 1.0 / 3.0).abs() < 1e-9, "{pass_rate}");
    assert_eq!(cycle["progress"], 0.75);

    let by_assignee = report.body["by_assignee"].as_array().unwrap();
    let theo = by_assignee
        .iter()
        .find(|row| row["assignee"]["name"] == "Theo Tester")
        .unwrap();
    assert_eq!(theo["total"], 1);
    assert_eq!(theo["counts"]["passed"], 1);
    let unassigned = by_assignee
        .iter()
        .find(|row| row["assignee"].is_null())
        .unwrap();
    assert_eq!(unassigned["total"], 3);

    let priorities: Vec<(&str, i64)> = report.body["by_priority"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["priority"].as_str().unwrap(),
                row["total"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(priorities, [("critical", 1), ("high", 2), ("low", 1)]);

    let problems: Vec<&str> = report.body["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["status"].as_str().unwrap())
        .collect();
    assert_eq!(problems, ["failed", "blocked"]);
    assert_eq!(report.body["problems"][0]["defects"][0]["ref"], "PAY-99");

    let timeline = report.body["timeline"].as_array().unwrap();
    assert_eq!(timeline.len(), 1);
    assert_eq!(timeline[0]["total"], 3);
}

#[sqlx::test]
async fn the_cycle_report_exports_safely(db: PgPool) {
    let s = setup(db, &four_cases()).await;
    s.result(0, "passed").await;

    let csv = s.get("/cycles/CHK-C1/report/export?format=csv").await;
    assert_eq!(csv.status, StatusCode::OK);
    assert!(csv.content_type.unwrap().starts_with("text/csv"));
    let disposition = csv.content_disposition.unwrap();
    assert!(disposition.starts_with("attachment;"), "{disposition}");
    assert!(disposition.contains("CHK-C1"), "{disposition}");
    assert_eq!(csv.headers["x-content-type-options"], "nosniff");
    let text = csv.text.trim_start_matches('\u{feff}');
    let mut lines = text.lines();
    assert!(lines.next().unwrap().starts_with("Key,Title,Priority"));
    assert!(
        text.contains("CHK-T1,Pay with Pix,Critical,,Passed,1"),
        "{text}"
    );
    // A title that looks like a formula is defused for spreadsheets.
    assert!(text.contains("\"'=HYPERLINK("), "{text}");

    let html = s.get("/cycles/CHK-C1/report/export?format=html").await;
    assert_eq!(html.status, StatusCode::OK);
    assert!(html.content_type.unwrap().starts_with("text/html"));
    assert!(html.content_disposition.unwrap().starts_with("inline"));
    let csp = html.headers["content-security-policy"].to_str().unwrap();
    assert!(csp.contains("default-src 'none'"), "{csp}");
    assert!(html.text.contains("Sprint 43 regression"));
    assert!(!html.text.contains("=HYPERLINK(\"http"), "escaped in HTML");

    let markdown = s.get("/cycles/CHK-C1/report/export?format=markdown").await;
    assert!(markdown.content_type.unwrap().starts_with("text/markdown"));
    assert!(
        markdown.text.contains("pass rate **100%**"),
        "{}",
        markdown.text
    );

    let unknown = s.get("/cycles/CHK-C1/report/export?format=xlsx").await;
    assert_eq!(unknown.status, StatusCode::BAD_REQUEST);
}

#[sqlx::test]
async fn the_trend_lists_cycles_and_days(db: PgPool) {
    let s = setup(db, &four_cases()[..2]).await;
    s.result(0, "passed").await;
    s.result(1, "failed").await;
    let second = s.app.create_cycle(&s.owner, &s.lib, "Smoke").await;
    assert_eq!(second, "CHK-C2");

    let trend = s.get("/reports/trend?days=14").await;
    assert_eq!(trend.status, StatusCode::OK, "{}", trend.body);
    let cycles = trend.body["cycles"].as_array().unwrap();
    assert_eq!(cycles.len(), 2);
    assert_eq!(cycles[0]["key"], "CHK-C1", "oldest first");
    assert_eq!(cycles[0]["pass_rate"], 0.5);
    assert!(cycles[1]["pass_rate"].is_null());
    let daily = trend.body["daily"].as_array().unwrap();
    assert_eq!(daily.len(), 14, "every day, zero-filled");
    let today = daily.last().unwrap();
    assert_eq!(today["total"], 2);
    assert_eq!(today["counts"]["failed"], 1);

    let invalid = s.get("/reports/trend?days=1000").await;
    assert_eq!(invalid.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test]
async fn coverage_follows_the_latest_result_of_each_requirement(db: PgPool) {
    let s = setup(db, &four_cases()).await;
    s.result(0, "passed").await;
    s.result(1, "failed").await;
    // PAY-3 is covered by a case that has never run.

    let coverage = s.get("/reports/coverage").await;
    assert_eq!(coverage.status, StatusCode::OK, "{}", coverage.body);
    assert_eq!(
        coverage.body["totals"],
        json!({ "passing": 1, "failing": 1, "uncovered": 1 })
    );
    let statuses: Vec<(&str, &str)> = coverage.body["requirements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["ref"].as_str().unwrap(), r["status"].as_str().unwrap()))
        .collect();
    assert_eq!(
        statuses,
        [
            ("PAY-2", "failing"),
            ("PAY-3", "uncovered"),
            ("PAY-1", "passing")
        ]
    );
    assert_eq!(
        coverage.body["requirements"][2]["cases"][0]["latest_status"],
        "passed"
    );

    // A newer pass turns the failing requirement green.
    s.rerun(1).await;
    s.result(1, "passed").await;
    let after = s.get("/reports/coverage").await;
    assert_eq!(after.body["totals"]["passing"], 2);
}

#[sqlx::test]
async fn cases_that_flip_are_flaky(db: PgPool) {
    let s = setup(db, &four_cases()[..2]).await;
    // Case 1 alternates; case 2 always passes.
    for (attempt, status) in ["passed", "failed", "passed", "failed"].iter().enumerate() {
        if attempt > 0 {
            s.rerun(0).await;
            s.rerun(1).await;
        }
        s.result(0, status).await;
        s.result(1, "passed").await;
    }

    let flaky = s.get("/reports/flaky").await;
    assert_eq!(flaky.status, StatusCode::OK, "{}", flaky.body);
    assert_eq!(flaky.body["window"], 10);
    assert_eq!(flaky.body["min_attempts"], 4);
    let cases = flaky.body["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 1, "{}", flaky.body);
    assert_eq!(cases[0]["key"], "CHK-T1");
    assert_eq!(
        cases[0]["score"],
        json!({ "attempts": 4, "flips": 3, "flip_rate": 1.0, "flaky": true })
    );
    assert_eq!(cases[0]["recent"].as_array().unwrap().len(), 4);
    assert_eq!(cases[0]["recent"][0]["cycle_key"], "CHK-C1");

    // A high threshold or a short window changes the verdict.
    let strict = s.get("/reports/flaky?window=3&threshold=1").await;
    assert_eq!(strict.body["cases"][0]["score"]["attempts"], 3);
    assert_eq!(strict.body["cases"][0]["score"]["flaky"], true);
    let invalid = s.get("/reports/flaky?window=2").await;
    assert_eq!(invalid.status, StatusCode::UNPROCESSABLE_ENTITY);

    let dashboard = s
        .app
        .get(
            &format!("/v1/workspaces/{}/dashboard", s.owner.workspace_id),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(dashboard.body["flaky_cases"], 1);
}

#[sqlx::test]
async fn the_dashboard_shows_real_numbers(db: PgPool) {
    let s = setup(db, &four_cases()).await;
    let path = format!("/v1/workspaces/{}/dashboard", s.owner.workspace_id);
    let empty = s.app.get(&path, Some(&s.owner.cookie)).await;
    assert_eq!(empty.status, StatusCode::OK, "{}", empty.body);
    assert_eq!(empty.body["active_cycles"], 1);
    assert_eq!(empty.body["latest_cycle"]["key"], "CHK-C1");
    assert!(empty.body["latest_cycle"]["pass_rate"].is_null());

    s.app
        .record_step(&s.owner, &s.lib, &s.executions[0], 1, "passed")
        .await;
    s.result(0, "passed").await;
    s.result(1, "failed").await;
    let after = s.app.get(&path, Some(&s.owner.cookie)).await;
    assert_eq!(after.body["latest_cycle"]["pass_rate"], 0.5);
    assert_eq!(after.body["latest_cycle"]["progress"], 0.5);
    let actions: Vec<&str> = after.body["recent_activity"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["action"].as_str().unwrap())
        .collect();
    assert_eq!(actions[0], "test_execution.result_recorded");
    assert!(
        !actions.contains(&"test_execution.step_recorded"),
        "step clicks are too noisy for the feed"
    );
    assert_eq!(after.body["recent_activity"][0]["actor_name"], "Olga Owner");

    // Finishing the cycle takes it off the active count.
    s.app
        .patch(
            &s.lib.path("/cycles/CHK-C1"),
            json!({ "status": "done" }),
            Some(&s.owner.cookie),
        )
        .await;
    let done = s.app.get(&path, Some(&s.owner.cookie)).await;
    assert_eq!(done.body["active_cycles"], 0);

    let stranger = s.app.register("Sam Stranger").await;
    let hidden = s.app.get(&path, Some(&stranger.cookie)).await;
    assert_eq!(hidden.status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn reports_are_not_found_for_non_members(db: PgPool) {
    let s = setup(db, &four_cases()[..1]).await;
    let stranger = s.app.register("Sam Stranger").await;
    for rest in [
        "/cycles/CHK-C1/report",
        "/cycles/CHK-C1/report/export?format=csv",
        "/reports/trend",
        "/reports/coverage",
        "/reports/flaky",
    ] {
        let response = s.app.get(&s.lib.path(rest), Some(&stranger.cookie)).await;
        assert_eq!(response.status, StatusCode::NOT_FOUND, "{rest}");
    }
}
