//! The demo seed behind `pnpm db:seed`: what it creates and that running it
//! again changes nothing.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use axum::http::StatusCode;
use common::TestApp;
use qa_hub_api::{
    seed::{self, DEMO_EMAIL, DEMO_PASSWORD, SectionReport, WORKSPACE_SLUG},
    storage::MemoryStorage,
};
use serde_json::json;
use sqlx::PgPool;

async fn run(db: &PgPool) -> Vec<SectionReport> {
    seed::run(db, &MemoryStorage::default()).await.unwrap()
}

async fn count(db: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

#[sqlx::test]
async fn seeding_twice_creates_everything_once(db: PgPool) {
    let first = run(&db).await;
    let second = run(&db).await;

    assert!(first.iter().all(|section| section.unchanged == 0));
    assert_eq!(
        second,
        [
            SectionReport {
                section: "users",
                created: 0,
                updated: 0,
                unchanged: 5
            },
            SectionReport {
                section: "workspace",
                created: 0,
                updated: 0,
                unchanged: 6
            },
            SectionReport {
                section: "projects",
                created: 0,
                updated: 0,
                unchanged: 3
            },
            SectionReport {
                section: "test cases",
                created: 0,
                updated: 0,
                unchanged: first[3].created
            },
            SectionReport {
                section: "test cycles",
                created: 0,
                updated: 0,
                unchanged: 3
            },
            SectionReport {
                section: "documents",
                created: 0,
                updated: 0,
                unchanged: 2
            },
        ]
    );
    assert_eq!(first[5].created, 2);
    assert_eq!(count(&db, "select count(*) from documents").await, 2);
    // No Atlassian connection: there are no real credentials to seed.
    assert_eq!(
        count(&db, "select count(*) from integration_connections").await,
        0
    );
    assert_eq!(first[4].created, 3);
    assert!(first[3].created >= 30, "{:?}", first[3]);
    assert_eq!(
        count(&db, "select count(*) from test_cases").await,
        i64::try_from(first[3].created).unwrap()
    );
    assert_eq!(count(&db, "select count(*) from users").await, 5);
    assert_eq!(count(&db, "select count(*) from workspaces").await, 1);
    assert_eq!(
        count(&db, "select count(*) from workspace_members").await,
        5
    );
    assert_eq!(count(&db, "select count(*) from projects").await, 3);
}

#[sqlx::test]
async fn the_demo_user_signs_in_and_owns_the_demo_workspace(db: PgPool) {
    run(&db).await;
    let app = TestApp::new(db);

    let login = app
        .post(
            "/v1/auth/login",
            json!({ "email": DEMO_EMAIL, "password": DEMO_PASSWORD }),
            None,
        )
        .await;
    assert_eq!(login.status, StatusCode::OK);
    let cookie = login.session_cookie();

    let me = app.get("/v1/me", Some(&cookie)).await;
    let membership = &me.body["memberships"][0];
    assert_eq!(membership["workspace"]["slug"], WORKSPACE_SLUG);
    assert_eq!(membership["workspace"]["name"], "Acme QA");
    assert_eq!(membership["role"], "owner");

    let workspace_id = membership["workspace"]["id"].as_str().unwrap();
    let projects = app
        .get(
            &format!("/v1/workspaces/{workspace_id}/projects"),
            Some(&cookie),
        )
        .await;
    let keys: Vec<&str> = projects
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["CHK", "MOB", "API"]);

    let members = app
        .get(
            &format!("/v1/workspaces/{workspace_id}/members"),
            Some(&cookie),
        )
        .await;
    let roles: Vec<(&str, &str)> = members
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|m| (m["email"].as_str().unwrap(), m["role"].as_str().unwrap()))
        .collect();
    assert_eq!(
        roles,
        [
            ("demo@qahub.dev", "owner"),
            ("admin@qahub.dev", "admin"),
            ("lead@qahub.dev", "lead"),
            ("tester@qahub.dev", "tester"),
            ("viewer@qahub.dev", "viewer"),
        ]
    );
}

#[sqlx::test]
async fn seeding_repairs_a_changed_password_and_role(db: PgPool) {
    run(&db).await;
    sqlx::query("update users set password_hash = 'x' where email = 'viewer@qahub.dev'")
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("update workspace_members set role = 'admin' where user_id = (select id from users where email = 'viewer@qahub.dev')")
        .execute(&db)
        .await
        .unwrap();

    let report = run(&db).await;

    assert_eq!(report[0].updated, 1, "password reset");
    assert_eq!(report[1].updated, 1, "role restored");
    let app = TestApp::new(db);
    let login = app
        .post(
            "/v1/auth/login",
            json!({ "email": "viewer@qahub.dev", "password": DEMO_PASSWORD }),
            None,
        )
        .await;
    assert_eq!(login.status, StatusCode::OK);
}

#[sqlx::test]
async fn the_demo_library_has_folders_history_and_links(db: PgPool) {
    run(&db).await;

    let chk_cases = count(
        &db,
        "select count(*) from test_cases c join projects p on p.id = c.project_id where p.key = 'CHK'",
    )
    .await;
    assert!(chk_cases >= 30, "{chk_cases} CHK cases");
    for key in ["MOB", "API"] {
        let n: i64 = sqlx::query_scalar(
            "select count(*) from test_cases c join projects p on p.id = c.project_id where p.key = $1",
        )
        .bind(key)
        .fetch_one(&db)
        .await
        .unwrap();
        assert!(n >= 3, "{key} has {n} cases");
    }
    assert!(
        count(
            &db,
            "select count(*) from test_folders where parent_id is not null"
        )
        .await
            > 0
    );
    assert!(count(&db, "select count(*) from test_cases where version > 1").await >= 5);
    assert!(count(&db, "select count(*) from test_case_links").await > 0);
    // Keys are contiguous from T1 and the counter is ready for the next one.
    assert_eq!(
        count(
            &db,
            "select count(*) from test_cases c join test_case_counters n using (project_id) \
             where c.number >= n.next_number"
        )
        .await,
        0
    );
    // History happened in the past, before now.
    assert_eq!(
        count(
            &db,
            "select count(*) from test_case_versions where created_at > now()"
        )
        .await,
        0
    );
}

#[sqlx::test]
async fn a_project_that_already_has_cases_is_left_alone(db: PgPool) {
    run(&db).await;
    sqlx::query("delete from test_cases where key = 'CHK-T1'")
        .execute(&db)
        .await
        .unwrap();
    let before = count(&db, "select count(*) from test_cases").await;

    run(&db).await;

    assert_eq!(count(&db, "select count(*) from test_cases").await, before);
}

#[sqlx::test]
async fn the_demo_cycles_have_results_history_and_evidence(db: PgPool) {
    let storage = MemoryStorage::default();
    seed::run(&db, &storage).await.unwrap();

    let cycles: Vec<(String, String, String)> =
        sqlx::query_as("select key, name, status::text from test_cycles order by number")
            .fetch_all(&db)
            .await
            .unwrap();
    assert_eq!(
        cycles,
        [
            (
                "CHK-C1".into(),
                "Sprint 41 regression".into(),
                "done".into()
            ),
            (
                "CHK-C2".into(),
                "Sprint 42 regression".into(),
                "done".into()
            ),
            (
                "CHK-C3".into(),
                "Release 2.3 smoke".into(),
                "in_progress".into()
            ),
        ]
    );
    // Finished regressions have no open executions; the smoke test does.
    assert_eq!(
        count(
            &db,
            "select count(*) from test_executions e join test_cycles c on c.id = e.cycle_id \
             where c.status = 'done' and e.status in ('not_run', 'in_progress')"
        )
        .await,
        0
    );
    assert!(
        count(
            &db,
            "select count(*) from test_executions e join test_cycles c on c.id = e.cycle_id \
             where c.status = 'in_progress' and e.status = 'not_run'"
        )
        .await
            > 0
    );
    assert!(
        count(
            &db,
            "select count(*) from test_executions where status = 'failed'"
        )
        .await
            >= 3
    );
    assert!(count(&db, "select count(*) from test_execution_defects").await >= 4);
    assert!(
        count(
            &db,
            "select count(*) from test_execution_runs where attempt > 1"
        )
        .await
            >= 4
    );
    assert!(count(&db, "select count(*) from test_step_results").await > 100);
    // The execution row mirrors its latest attempt.
    assert_eq!(
        count(
            &db,
            "select count(*) from test_executions e join test_execution_runs r \
             on r.execution_id = e.id and r.attempt = e.attempts where r.status <> e.status"
        )
        .await,
        0
    );
    // Evidence rows point at stored objects, and results are in the past.
    assert_eq!(count(&db, "select count(*) from evidence_files").await, 2);
    assert_eq!(storage.len(), 2);
    assert_eq!(
        count(
            &db,
            "select count(*) from test_execution_runs where executed_at > now() or started_at > now()"
        )
        .await,
        0
    );
}
