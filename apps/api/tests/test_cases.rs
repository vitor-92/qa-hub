//! Test cases: keys, versions, optimistic concurrency, filters, bulk edits
//! and the authorization boundaries.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use axum::http::StatusCode;
use common::{Library, TestApp, TestUser};
use serde_json::{Value, json};
use sqlx::PgPool;

fn pix_case() -> Value {
    json!({
        "title": "Pix QR code expires after 30 minutes",
        "objective": "An unpaid Pix order is cancelled when its QR code expires.",
        "priority": "critical",
        "status": "ready",
        "type": "e2e",
        "automation": "to_automate",
        "labels": ["pix", "payments"],
        "estimated_minutes": 15,
        "steps": [
            { "action": "Place an order paying with Pix", "expected_result": "A QR code is shown" },
            { "action": "Wait 30 minutes", "test_data": "clock +30 min", "expected_result": "The QR code expires" },
            { "action": "Open the order", "expected_result": "The order is cancelled" }
        ],
        "links": [{ "kind": "jira_issue", "ref": "PAY-412", "title": "Pix payments" }]
    })
}

async fn patch_case(
    app: &TestApp,
    user: &TestUser,
    lib: &Library,
    key: &str,
    body: Value,
) -> common::TestResponse {
    app.patch(
        &lib.path(&format!("/cases/{key}")),
        body,
        Some(&user.cookie),
    )
    .await
}

fn keys(page: &Value) -> Vec<&str> {
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["key"].as_str().unwrap())
        .collect()
}

#[sqlx::test]
async fn a_new_case_gets_the_next_key_and_version_1(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;

    let case = app.create_case(&ana, &lib, pix_case()).await;

    assert_eq!(case["key"], "CHK-T1");
    assert_eq!(case["version"], 1);
    assert_eq!(case["type"], "e2e");
    assert_eq!(case["steps"].as_array().unwrap().len(), 3);
    assert_eq!(case["steps"][1]["test_data"], "clock +30 min");
    assert_eq!(case["steps"][0]["test_data"], "");
    assert_eq!(case["links"][0]["ref"], "PAY-412");
    assert_eq!(case["source"], "manual");
    assert_eq!(case["created_by"]["name"], "Ana Souza");
    assert!(case["folder_id"].is_null());

    let second = app
        .create_case(&ana, &lib, json!({ "title": "Second" }))
        .await;
    assert_eq!(second["key"], "CHK-T2");
    assert_eq!(second["priority"], "medium");
    assert_eq!(second["status"], "draft");

    // Each project counts on its own.
    let mobile = app.library(&ana, "MOB").await;
    let first_mobile = app
        .create_case(&ana, &mobile, json!({ "title": "Login" }))
        .await;
    assert_eq!(first_mobile["key"], "MOB-T1");

    let history = app
        .get(&lib.path("/cases/CHK-T1/versions"), Some(&ana.cookie))
        .await;
    assert_eq!(history.status, StatusCode::OK);
    assert_eq!(history.body[0]["version"], 1);
    assert_eq!(history.body[0]["change"], "created");
    assert!(
        app.audit_actions()
            .await
            .contains(&"test_case.created".to_owned())
    );
}

/// Keys come from a locked counter row, so creates that race each other
/// still get distinct, gapless numbers.
#[sqlx::test]
async fn concurrent_creates_get_distinct_keys(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;

    let path = lib.path("/cases");
    let creates = (0..20).map(|i| {
        app.post(
            &path,
            json!({ "title": format!("Case {i}") }),
            Some(&ana.cookie),
        )
    });
    let responses = futures_join_all(creates).await;

    let mut keys: Vec<String> = responses
        .iter()
        .map(|r| {
            assert_eq!(r.status, StatusCode::CREATED, "{}", r.body);
            r.body["key"].as_str().unwrap().to_owned()
        })
        .collect();
    keys.sort_by_key(|key| key[5..].parse::<u32>().unwrap());
    let expected: Vec<String> = (1..=20).map(|n| format!("CHK-T{n}")).collect();
    assert_eq!(keys, expected);
}

/// Polls every future at once on the current task, like `join_all`.
async fn futures_join_all<F: std::future::Future>(
    futures: impl Iterator<Item = F>,
) -> Vec<F::Output> {
    let handles: Vec<_> = futures.map(Box::pin).collect();
    let mut outputs: Vec<Option<F::Output>> = handles.iter().map(|_| None).collect();
    let mut handles: Vec<Option<_>> = handles.into_iter().map(Some).collect();
    std::future::poll_fn(|cx| {
        let mut pending = false;
        for (slot, output) in handles.iter_mut().zip(outputs.iter_mut()) {
            if let Some(future) = slot {
                match future.as_mut().poll(cx) {
                    std::task::Poll::Ready(value) => {
                        *output = Some(value);
                        *slot = None;
                    }
                    std::task::Poll::Pending => pending = true,
                }
            }
        }
        if pending {
            std::task::Poll::Pending
        } else {
            std::task::Poll::Ready(())
        }
    })
    .await;
    outputs.into_iter().map(Option::unwrap).collect()
}

#[sqlx::test]
async fn an_edit_bumps_the_version_and_keeps_a_snapshot(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;
    app.create_case(&ana, &lib, pix_case()).await;

    let edited = patch_case(
        &app,
        &ana,
        &lib,
        "CHK-T1",
        json!({
            "version": 1,
            "priority": "high",
            "steps": [{ "action": "Only step", "expected_result": "Done" }]
        }),
    )
    .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.body);
    assert_eq!(edited.body["version"], 2);
    assert_eq!(edited.body["priority"], "high");
    assert_eq!(edited.body["title"], "Pix QR code expires after 30 minutes");
    assert_eq!(edited.body["steps"].as_array().unwrap().len(), 1);

    let v1 = app
        .get(&lib.path("/cases/CHK-T1/versions/1"), Some(&ana.cookie))
        .await;
    assert_eq!(v1.status, StatusCode::OK);
    assert_eq!(v1.body["content"]["priority"], "critical");
    assert_eq!(v1.body["content"]["steps"].as_array().unwrap().len(), 3);
    let v2 = app
        .get(&lib.path("/cases/CHK-T1/versions/2"), Some(&ana.cookie))
        .await;
    assert_eq!(v2.body["change"], "edited");
    assert_eq!(v2.body["author"]["name"], "Ana Souza");
    assert_eq!(v2.body["content"]["priority"], "high");

    // Saving the same content again is not a new version.
    let same = patch_case(
        &app,
        &ana,
        &lib,
        "CHK-T1",
        json!({ "version": 2, "priority": "high", "title": "  Pix QR code expires after 30 minutes " }),
    )
    .await;
    assert_eq!(same.status, StatusCode::OK);
    assert_eq!(same.body["version"], 2);

    // Neither is moving it to another folder.
    let folder = app.create_folder(&ana, &lib, "Pix", None).await;
    let moved = patch_case(
        &app,
        &ana,
        &lib,
        "CHK-T1",
        json!({ "version": 2, "folder_id": folder }),
    )
    .await;
    assert_eq!(moved.body["version"], 2);
    assert_eq!(moved.body["folder_id"], folder.as_str());

    let versions = app
        .get(&lib.path("/cases/CHK-T1/versions"), Some(&ana.cookie))
        .await;
    assert_eq!(versions.body.as_array().unwrap().len(), 2);
}

#[sqlx::test]
async fn versions_are_immutable_in_the_database(db: PgPool) {
    let app = TestApp::new(db.clone());
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;
    app.create_case(&ana, &lib, pix_case()).await;

    let update = sqlx::query("update test_case_versions set snapshot = '{}'::jsonb")
        .execute(&db)
        .await;
    assert!(update.is_err(), "the trigger refuses updates");
}

#[sqlx::test]
async fn a_stale_version_is_a_conflict(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let bruno = app.register("Bruno Lima").await;
    app.add_member(&ana, &bruno, "tester").await;
    let lib = app.library(&ana, "CHK").await;
    app.create_case(&ana, &lib, pix_case()).await;

    // Both opened version 1; Ana saves first.
    let first = patch_case(
        &app,
        &ana,
        &lib,
        "CHK-T1",
        json!({ "version": 1, "status": "deprecated" }),
    )
    .await;
    let second = patch_case(
        &app,
        &bruno,
        &lib,
        "CHK-T1",
        json!({ "version": 1, "priority": "low" }),
    )
    .await;

    assert_eq!(first.status, StatusCode::OK);
    assert_eq!(second.status, StatusCode::CONFLICT);
    assert_eq!(second.error_code(), "version_conflict");
    let current = app.get(&lib.path("/cases/CHK-T1"), Some(&ana.cookie)).await;
    assert_eq!(
        current.body["priority"], "critical",
        "Bruno's change was not applied"
    );

    // Racing saves of the same version: exactly one wins.
    let (a, b) = tokio::join!(
        patch_case(
            &app,
            &ana,
            &lib,
            "CHK-T1",
            json!({ "version": 2, "title": "A" })
        ),
        patch_case(
            &app,
            &bruno,
            &lib,
            "CHK-T1",
            json!({ "version": 2, "title": "B" })
        ),
    );
    let mut statuses = [a.status, b.status];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT]);
}

#[sqlx::test]
async fn invalid_cases_are_rejected_field_by_field(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let stranger = app.register("Sam Stranger").await;
    let lib = app.library(&ana, "CHK").await;

    let response = app
        .post(
            &lib.path("/cases"),
            json!({
                "title": "  ",
                "labels": ["has space"],
                "estimated_minutes": 0,
                "owner_id": stranger.id,
                "steps": [{ "action": "", "expected_result": "Something" }],
                "links": [{ "kind": "url", "ref": "not a url" }]
            }),
            Some(&ana.cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(response.error_code(), "validation_failed");
    let fields: Vec<&str> = response.body["error"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["field"].as_str().unwrap())
        .collect();
    assert_eq!(
        fields,
        [
            "title",
            "estimated_minutes",
            "labels",
            "steps[0].action",
            "links[0].ref",
            "owner_id"
        ]
    );

    let unknown_enum = app
        .post(
            &lib.path("/cases"),
            json!({ "title": "X", "priority": "urgent" }),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(unknown_enum.status, StatusCode::BAD_REQUEST);

    let folder_elsewhere = app
        .post(
            &lib.path("/cases"),
            json!({ "title": "X", "folder_id": "00000000-0000-0000-0000-000000000001" }),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(folder_elsewhere.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test]
async fn a_case_is_found_by_key_or_id_only_in_its_own_project(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;
    let other = app.library(&ana, "MOB").await;
    let case = app.create_case(&ana, &lib, pix_case()).await;
    let id = case["id"].as_str().unwrap();

    let by_id = app
        .get(&lib.path(&format!("/cases/{id}")), Some(&ana.cookie))
        .await;
    let by_key = app.get(&lib.path("/cases/chk-t1"), Some(&ana.cookie)).await;
    assert_eq!(by_id.status, StatusCode::OK);
    assert_eq!(by_key.body["id"], id);

    let wrong_project = app
        .get(&other.path(&format!("/cases/{id}")), Some(&ana.cookie))
        .await;
    assert_eq!(wrong_project.status, StatusCode::NOT_FOUND);
    let wrong_history = app
        .get(
            &other.path(&format!("/cases/{id}/versions")),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(wrong_history.status, StatusCode::NOT_FOUND);
    let wrong_update = patch_case(
        &app,
        &ana,
        &other,
        id,
        json!({ "version": 1, "title": "X" }),
    )
    .await;
    assert_eq!(wrong_update.status, StatusCode::NOT_FOUND);
    let missing = app
        .get(&lib.path("/cases/CHK-T99"), Some(&ana.cookie))
        .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
}

/// Every write on the library, sent as `user`.
async fn library_writes(
    app: &TestApp,
    lib: &Library,
    user: &TestUser,
    case_id: &str,
) -> Vec<common::TestResponse> {
    let cookie = user.cookie.as_str();
    vec![
        app.post(&lib.path("/cases"), json!({ "title": "X" }), Some(cookie))
            .await,
        patch_case(
            app,
            user,
            lib,
            "CHK-T1",
            json!({ "version": 1, "title": "X" }),
        )
        .await,
        app.post(&lib.path("/cases/CHK-T1/archive"), json!({}), Some(cookie))
            .await,
        app.post(
            &lib.path("/cases/CHK-T1/duplicate"),
            json!({}),
            Some(cookie),
        )
        .await,
        app.post(
            &lib.path("/cases/CHK-T1/versions/1/restore"),
            json!({ "version": 1 }),
            Some(cookie),
        )
        .await,
        app.post(
            &lib.path("/cases/bulk"),
            json!({ "case_ids": [case_id], "status": "ready" }),
            Some(cookie),
        )
        .await,
        app.post_raw(
            &lib.path("/cases/import"),
            "text/csv",
            "Title\nX\n",
            Some(cookie),
        )
        .await,
    ]
}

#[sqlx::test]
async fn roles_decide_who_reads_and_who_writes(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let vera = app.register("Vera Viewer").await;
    let theo = app.register("Theo Tester").await;
    let outsider = app.register("Otto Outsider").await;
    app.add_member(&ana, &vera, "viewer").await;
    app.add_member(&ana, &theo, "tester").await;
    let lib = app.library(&ana, "CHK").await;
    let case = app.create_case(&ana, &lib, pix_case()).await;
    let id = case["id"].as_str().unwrap();

    for path in [
        "/cases",
        "/cases/CHK-T1",
        "/cases/CHK-T1/versions",
        "/cases/CHK-T1/versions/1",
        "/cases/export",
    ] {
        let response = app.get(&lib.path(path), Some(&vera.cookie)).await;
        assert_eq!(response.status, StatusCode::OK, "viewer reads {path}");
        let response = app.get(&lib.path(path), Some(&outsider.cookie)).await;
        assert_eq!(
            response.status,
            StatusCode::NOT_FOUND,
            "outsider reads {path}"
        );
    }

    for response in library_writes(&app, &lib, &vera, id).await {
        assert_eq!(response.status, StatusCode::FORBIDDEN, "{}", response.body);
    }
    // Someone outside the workspace learns nothing, not even that it exists.
    for response in library_writes(&app, &lib, &outsider, id).await {
        assert_eq!(response.status, StatusCode::NOT_FOUND, "{}", response.body);
    }
    // Nor through a project of their own, naming this project's case.
    let own = app.library(&outsider, "OUT").await;
    let by_key = patch_case(
        &app,
        &outsider,
        &own,
        "CHK-T1",
        json!({ "version": 1, "title": "X" }),
    )
    .await;
    assert_eq!(by_key.status, StatusCode::NOT_FOUND);
    let by_id = app
        .post(
            &own.path(&format!("/cases/{id}/archive")),
            json!({}),
            Some(&outsider.cookie),
        )
        .await;
    assert_eq!(by_id.status, StatusCode::NOT_FOUND);
    let bulk = app
        .post(
            &own.path("/cases/bulk"),
            json!({ "case_ids": [id], "status": "deprecated" }),
            Some(&outsider.cookie),
        )
        .await;
    assert_eq!(bulk.status, StatusCode::UNPROCESSABLE_ENTITY);
    let untouched = app.get(&lib.path("/cases/CHK-T1"), Some(&ana.cookie)).await;
    assert_eq!(untouched.body["version"], 1);
    assert_eq!(untouched.body["archived_at"], Value::Null);

    let tester = patch_case(
        &app,
        &theo,
        &lib,
        "CHK-T1",
        json!({ "version": 1, "status": "draft" }),
    )
    .await;
    assert_eq!(tester.status, StatusCode::OK);
    assert_eq!(tester.body["updated_by"]["name"], "Theo Tester");
}

#[sqlx::test]
async fn an_archived_project_is_read_only(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;
    app.create_case(&ana, &lib, pix_case()).await;
    app.patch(
        &format!(
            "/v1/workspaces/{}/projects/{}",
            lib.workspace_id, lib.project_id
        ),
        json!({ "archived": true }),
        Some(&ana.cookie),
    )
    .await;

    let read = app.get(&lib.path("/cases/CHK-T1"), Some(&ana.cookie)).await;
    let write = patch_case(
        &app,
        &ana,
        &lib,
        "CHK-T1",
        json!({ "version": 1, "title": "X" }),
    )
    .await;
    assert_eq!(read.status, StatusCode::OK);
    assert_eq!(write.status, StatusCode::CONFLICT);
    assert_eq!(write.error_code(), "project_archived");
}

#[sqlx::test]
async fn the_list_filters_sorts_and_pages_on_the_server(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let theo = app.register("Theo Tester").await;
    app.add_member(&ana, &theo, "tester").await;
    let lib = app.library(&ana, "CHK").await;
    let payment = app.create_folder(&ana, &lib, "Payment", None).await;
    let pix = app.create_folder(&ana, &lib, "Pix", Some(&payment)).await;

    for body in [
        json!({ "title": "Cart keeps items after login", "priority": "low", "labels": ["cart"] }),
        json!({ "title": "Card declined", "priority": "critical", "status": "ready", "folder_id": payment, "labels": ["card", "payments"] }),
        json!({ "title": "Pix QR expires", "priority": "high", "status": "ready", "folder_id": pix, "labels": ["pix", "payments"], "owner_id": theo.id }),
        json!({ "title": "100% discount coupon", "priority": "medium", "type": "regression" }),
    ] {
        app.create_case(&ana, &lib, body).await;
    }
    let (app, cookie) = (&app, ana.cookie.as_str());
    let list = |query: &str| {
        let path = lib.path(&format!("/cases?{query}"));
        async move { app.get(&path, Some(cookie)).await }
    };

    let all = list("sort=key").await;
    assert_eq!(all.status, StatusCode::OK);
    assert_eq!(all.body["total"], 4);
    assert_eq!(keys(&all.body), ["CHK-T1", "CHK-T2", "CHK-T3", "CHK-T4"]);
    assert!(all.body["items"][0].get("steps").is_none(), "light rows");

    assert_eq!(
        keys(&list("status=ready&sort=key").await.body),
        ["CHK-T2", "CHK-T3"]
    );
    assert_eq!(
        keys(&list("priority=critical,low&sort=key").await.body),
        ["CHK-T1", "CHK-T2"]
    );
    assert_eq!(keys(&list("type=regression").await.body), ["CHK-T4"]);
    assert_eq!(
        keys(&list("label=pix,cart&sort=key").await.body),
        ["CHK-T1", "CHK-T3"]
    );
    assert_eq!(
        keys(&list(&format!("owner_id={}", theo.id)).await.body),
        ["CHK-T3"]
    );
    assert_eq!(keys(&list("q=card").await.body), ["CHK-T2"]);
    assert_eq!(keys(&list("q=chk-t4").await.body), ["CHK-T4"]);
    // `%` is matched literally, not as a wildcard.
    assert_eq!(keys(&list("q=100%25").await.body), ["CHK-T4"]);
    assert_eq!(keys(&list("q=%25").await.body), ["CHK-T4"]);

    assert_eq!(
        keys(&list(&format!("folder={payment}&sort=key")).await.body),
        ["CHK-T2", "CHK-T3"]
    );
    assert_eq!(
        keys(
            &list(&format!("folder={payment}&include_subfolders=false"))
                .await
                .body
        ),
        ["CHK-T2"]
    );
    assert_eq!(
        keys(&list("folder=root&sort=key").await.body),
        ["CHK-T1", "CHK-T4"]
    );

    assert_eq!(
        keys(&list("sort=priority").await.body),
        ["CHK-T2", "CHK-T3", "CHK-T4", "CHK-T1"],
        "critical first"
    );
    assert_eq!(
        keys(&list("sort=priority&order=desc").await.body),
        ["CHK-T1", "CHK-T4", "CHK-T3", "CHK-T2"]
    );
    assert_eq!(
        keys(&list("sort=title").await.body),
        ["CHK-T4", "CHK-T2", "CHK-T1", "CHK-T3"]
    );

    let page = list("sort=key&per_page=3&page=2").await;
    assert_eq!(page.body["total"], 4);
    assert_eq!(page.body["page"], 2);
    assert_eq!(keys(&page.body), ["CHK-T4"]);

    for bad in ["status=approved", "per_page=101", "page=0", "folder=nope"] {
        let response = list(bad).await;
        assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    }
    assert_eq!(list("sort=size").await.status, StatusCode::BAD_REQUEST);
}

#[sqlx::test]
async fn archived_cases_leave_the_list_and_come_back(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;
    app.create_case(&ana, &lib, json!({ "title": "Old flow" }))
        .await;
    app.create_case(&ana, &lib, json!({ "title": "New flow" }))
        .await;

    let archived = app
        .post(
            &lib.path("/cases/CHK-T1/archive"),
            json!({}),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(archived.status, StatusCode::OK);
    assert!(archived.body["archived_at"].is_string());
    assert_eq!(archived.body["version"], 1, "archiving is not an edit");

    let active = app.get(&lib.path("/cases"), Some(&ana.cookie)).await;
    let only_archived = app
        .get(&lib.path("/cases?archived=true"), Some(&ana.cookie))
        .await;
    assert_eq!(keys(&active.body), ["CHK-T2"]);
    assert_eq!(keys(&only_archived.body), ["CHK-T1"]);

    let restored = app
        .post(
            &lib.path("/cases/CHK-T1/restore"),
            json!({}),
            Some(&ana.cookie),
        )
        .await;
    assert!(restored.body["archived_at"].is_null());
    let actions = app.audit_actions().await;
    assert!(actions.contains(&"test_case.archived".to_owned()));
    assert!(actions.contains(&"test_case.restored".to_owned()));

    let workspace = app
        .get(
            &format!("/v1/workspaces/{}", lib.workspace_id),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(workspace.body["test_case_count"], 2);
}

#[sqlx::test]
async fn duplicating_makes_a_draft_copy_with_a_new_key(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;
    let folder = app.create_folder(&ana, &lib, "Pix", None).await;
    let mut body = pix_case();
    body["folder_id"] = json!(folder);
    app.create_case(&ana, &lib, body).await;

    let copy = app
        .post(
            &lib.path("/cases/CHK-T1/duplicate"),
            json!({}),
            Some(&ana.cookie),
        )
        .await;

    assert_eq!(copy.status, StatusCode::CREATED, "{}", copy.body);
    assert_eq!(copy.body["key"], "CHK-T2");
    assert_eq!(
        copy.body["title"],
        "Pix QR code expires after 30 minutes (copy)"
    );
    assert_eq!(copy.body["status"], "draft");
    assert_eq!(copy.body["version"], 1);
    assert_eq!(copy.body["folder_id"], folder.as_str());
    assert_eq!(copy.body["steps"].as_array().unwrap().len(), 3);
    assert_eq!(copy.body["links"][0]["ref"], "PAY-412");
    assert_eq!(copy.body["source_meta"]["duplicated_from"], "CHK-T1");
}

#[sqlx::test]
async fn a_copy_does_not_keep_an_owner_who_left(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let theo = app.register("Theo Tester").await;
    app.add_member(&ana, &theo, "tester").await;
    let lib = app.library(&ana, "CHK").await;
    let mut body = pix_case();
    body["owner_id"] = json!(theo.id);
    app.create_case(&ana, &lib, body).await;
    let removed = app
        .delete(
            &format!("/v1/workspaces/{}/members/{}", lib.workspace_id, theo.id),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT);

    let copy = app
        .post(
            &lib.path("/cases/CHK-T1/duplicate"),
            json!({}),
            Some(&ana.cookie),
        )
        .await;

    assert_eq!(copy.status, StatusCode::CREATED, "{}", copy.body);
    assert_eq!(copy.body["owner"], Value::Null);
}

#[sqlx::test]
async fn restoring_a_version_creates_a_new_one(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;
    app.create_case(&ana, &lib, pix_case()).await;
    patch_case(
        &app,
        &ana,
        &lib,
        "CHK-T1",
        json!({ "version": 1, "title": "Renamed", "steps": [] }),
    )
    .await;

    let stale = app
        .post(
            &lib.path("/cases/CHK-T1/versions/1/restore"),
            json!({ "version": 1 }),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(stale.error_code(), "version_conflict");

    let restored = app
        .post(
            &lib.path("/cases/CHK-T1/versions/1/restore"),
            json!({ "version": 2 }),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(restored.status, StatusCode::OK, "{}", restored.body);
    assert_eq!(restored.body["version"], 3);
    assert_eq!(
        restored.body["title"],
        "Pix QR code expires after 30 minutes"
    );
    assert_eq!(restored.body["steps"].as_array().unwrap().len(), 3);

    let history = app
        .get(&lib.path("/cases/CHK-T1/versions"), Some(&ana.cookie))
        .await;
    let changes: Vec<(i64, &str)> = history
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            (
                v["version"].as_i64().unwrap(),
                v["change"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(changes, [(3, "restored"), (2, "edited"), (1, "created")]);
    assert_eq!(history.body[0]["restored_from"], 1);

    let missing = app
        .post(
            &lib.path("/cases/CHK-T1/versions/9/restore"),
            json!({ "version": 3 }),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn bulk_edits_apply_to_every_case_or_none(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;
    let other = app.library(&ana, "MOB").await;
    let folder = app.create_folder(&ana, &lib, "Regression", None).await;
    let a = app
        .create_case(&ana, &lib, json!({ "title": "A", "status": "ready" }))
        .await;
    let b = app.create_case(&ana, &lib, json!({ "title": "B" })).await;
    let foreign = app
        .create_case(&ana, &other, json!({ "title": "Other" }))
        .await;

    let refused = app
        .post(
            &lib.path("/cases/bulk"),
            json!({ "case_ids": [a["id"], foreign["id"]], "status": "deprecated", "folder_id": folder }),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    let untouched = app.get(&lib.path("/cases/CHK-T1"), Some(&ana.cookie)).await;
    assert_eq!(untouched.body["status"], "ready");
    assert!(untouched.body["folder_id"].is_null());

    let nothing = app
        .post(
            &lib.path("/cases/bulk"),
            json!({ "case_ids": [a["id"]] }),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(nothing.status, StatusCode::UNPROCESSABLE_ENTITY);

    let done = app
        .post(
            &lib.path("/cases/bulk"),
            json!({ "case_ids": [a["id"], b["id"]], "status": "ready", "priority": "high", "folder_id": folder }),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(done.status, StatusCode::OK, "{}", done.body);
    assert_eq!(done.body["updated"], 2);

    let a_now = app.get(&lib.path("/cases/CHK-T1"), Some(&ana.cookie)).await;
    let b_now = app.get(&lib.path("/cases/CHK-T2"), Some(&ana.cookie)).await;
    assert_eq!(a_now.body["folder_id"], folder.as_str());
    assert_eq!(a_now.body["priority"], "high");
    assert_eq!(a_now.body["version"], 2);
    assert_eq!(b_now.body["status"], "ready");
    let history = app
        .get(&lib.path("/cases/CHK-T2/versions"), Some(&ana.cookie))
        .await;
    assert_eq!(history.body[0]["change"], "bulk_edited");
    assert!(
        app.audit_actions()
            .await
            .contains(&"test_cases.bulk_updated".to_owned())
    );
}
