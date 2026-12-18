//! The folder tree of a project's test case library.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use axum::http::StatusCode;
use common::TestApp;
use serde_json::{Value, json};
use sqlx::PgPool;

fn names_by_parent(body: &Value, parent: Option<&str>) -> Vec<String> {
    body.as_array()
        .unwrap()
        .iter()
        .filter(|f| f["parent_id"].as_str() == parent)
        .map(|f| f["name"].as_str().unwrap().to_owned())
        .collect()
}

#[sqlx::test]
async fn folders_form_a_tree_in_creation_order(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;

    let payment = app.create_folder(&ana, &lib, "Payment", None).await;
    app.create_folder(&ana, &lib, "Cart", None).await;
    app.create_folder(&ana, &lib, "Pix", Some(&payment)).await;
    app.create_folder(&ana, &lib, "Credit card", Some(&payment))
        .await;

    let list = app.get(&lib.path("/folders"), Some(&ana.cookie)).await;
    assert_eq!(list.status, StatusCode::OK);
    assert_eq!(names_by_parent(&list.body, None), ["Payment", "Cart"]);
    assert_eq!(
        names_by_parent(&list.body, Some(&payment)),
        ["Pix", "Credit card"]
    );
    assert_eq!(list.body[0]["case_count"], 0);
    assert!(
        app.audit_actions()
            .await
            .contains(&"test_folder.created".to_owned())
    );
}

#[sqlx::test]
async fn sibling_names_are_unique_ignoring_case(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;
    let payment = app.create_folder(&ana, &lib, "Payment", None).await;
    app.create_folder(&ana, &lib, "Pix", Some(&payment)).await;

    let duplicate = app
        .post(
            &lib.path("/folders"),
            json!({ "name": "PIX", "parent_id": payment }),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(duplicate.status, StatusCode::CONFLICT);

    // The same name is fine under another parent, including the top level.
    app.create_folder(&ana, &lib, "Pix", None).await;
}

#[sqlx::test]
async fn invalid_names_and_foreign_parents_are_rejected(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;
    let other = app.library(&ana, "MOB").await;
    let foreign = app.create_folder(&ana, &other, "Login", None).await;

    for (body, field) in [
        (json!({ "name": "Payment/Pix" }), "name"),
        (json!({ "name": "   " }), "name"),
        (json!({ "name": "x".repeat(121) }), "name"),
        (json!({ "name": "Pix", "parent_id": foreign }), "parent_id"),
    ] {
        let response = app
            .post(&lib.path("/folders"), body.clone(), Some(&ana.cookie))
            .await;
        assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(response.body["error"]["fields"][0]["field"], field);
    }
}

#[sqlx::test]
async fn renaming_keeps_the_folder_in_place(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;
    let cart = app.create_folder(&ana, &lib, "Cart", None).await;
    app.create_folder(&ana, &lib, "Shipping", None).await;

    let renamed = app
        .patch(
            &lib.path(&format!("/folders/{cart}")),
            json!({ "name": " Basket " }),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(renamed.status, StatusCode::OK, "{}", renamed.body);
    assert_eq!(renamed.body["name"], "Basket");
    assert_eq!(renamed.body["position"], 0);

    let clash = app
        .patch(
            &lib.path(&format!("/folders/{cart}")),
            json!({ "name": "shipping" }),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(clash.status, StatusCode::CONFLICT);
}

#[sqlx::test]
async fn a_folder_cannot_move_into_itself_or_its_subfolders(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;
    let payment = app.create_folder(&ana, &lib, "Payment", None).await;
    let card = app.create_folder(&ana, &lib, "Card", Some(&payment)).await;
    let threeds = app.create_folder(&ana, &lib, "3DS", Some(&card)).await;

    for target in [&payment, &card, &threeds] {
        let response = app
            .post(
                &lib.path(&format!("/folders/{payment}/move")),
                json!({ "parent_id": target }),
                Some(&ana.cookie),
            )
            .await;
        assert_eq!(
            response.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "moving Payment under {target}"
        );
        assert_eq!(response.body["error"]["fields"][0]["field"], "parent_id");
    }

    // Moving a subfolder up to the top level is fine.
    let moved = app
        .post(
            &lib.path(&format!("/folders/{threeds}/move")),
            json!({ "parent_id": null }),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(moved.status, StatusCode::OK, "{}", moved.body);
    assert!(moved.body["parent_id"].is_null());
    assert_eq!(moved.body["position"], 1, "placed after Payment");
}

#[sqlx::test]
async fn a_move_can_choose_the_position_among_siblings(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;
    app.create_folder(&ana, &lib, "Cart", None).await;
    app.create_folder(&ana, &lib, "Payment", None).await;
    let shipping = app.create_folder(&ana, &lib, "Shipping", None).await;

    let moved = app
        .post(
            &lib.path(&format!("/folders/{shipping}/move")),
            json!({ "parent_id": null, "position": 0 }),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(moved.status, StatusCode::OK, "{}", moved.body);

    let list = app.get(&lib.path("/folders"), Some(&ana.cookie)).await;
    assert_eq!(
        names_by_parent(&list.body, None),
        ["Shipping", "Cart", "Payment"]
    );
}

/// Two opposite moves at the same time (A under B, B under A) would each
/// pass a cycle check on their own. The tree lock lets only one through.
#[sqlx::test]
async fn concurrent_opposite_moves_cannot_create_a_cycle(db: PgPool) {
    let app = TestApp::new(db.clone());
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;
    let a = app.create_folder(&ana, &lib, "A", None).await;
    let b = app.create_folder(&ana, &lib, "B", None).await;

    let move_a = lib.path(&format!("/folders/{a}/move"));
    let move_b = lib.path(&format!("/folders/{b}/move"));
    for _ in 0..5 {
        let (first, second) = tokio::join!(
            app.post(&move_a, json!({ "parent_id": b }), Some(&ana.cookie)),
            app.post(&move_b, json!({ "parent_id": a }), Some(&ana.cookie)),
        );
        let statuses = [first.status, second.status];
        assert!(
            statuses.contains(&StatusCode::UNPROCESSABLE_ENTITY),
            "one move must be refused: {statuses:?}"
        );

        let cycles: i64 = sqlx::query_scalar(
            "select count(*) from test_folders a join test_folders b on a.parent_id = b.id and b.parent_id = a.id",
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(cycles, 0);

        // Reset both to the top level for the next round.
        for id in [&a, &b] {
            app.post(
                &lib.path(&format!("/folders/{id}/move")),
                json!({ "parent_id": null }),
                Some(&ana.cookie),
            )
            .await;
        }
    }
}

#[sqlx::test]
async fn only_folders_without_cases_can_be_deleted(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;
    let payment = app.create_folder(&ana, &lib, "Payment", None).await;
    let pix = app.create_folder(&ana, &lib, "Pix", Some(&payment)).await;
    let empty = app.create_folder(&ana, &lib, "Empty", Some(&payment)).await;
    let case = app
        .create_case(
            &ana,
            &lib,
            json!({ "title": "Pay with Pix", "folder_id": pix }),
        )
        .await;
    // Archived cases still count: deleting would lose them.
    let archive = app
        .post(
            &lib.path(&format!("/cases/{}/archive", case["key"].as_str().unwrap())),
            json!({}),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(archive.status, StatusCode::OK);

    let refused = app
        .delete(&lib.path(&format!("/folders/{payment}")), Some(&ana.cookie))
        .await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    assert_eq!(refused.error_code(), "folder_not_empty");

    let deleted = app
        .delete(&lib.path(&format!("/folders/{empty}")), Some(&ana.cookie))
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);

    // Move the case out, then the whole subtree goes.
    let moved = app
        .post(
            &lib.path("/cases/bulk"),
            json!({ "case_ids": [case["id"]], "folder_id": null }),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(moved.status, StatusCode::OK, "{}", moved.body);
    let deleted = app
        .delete(&lib.path(&format!("/folders/{payment}")), Some(&ana.cookie))
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    let list = app.get(&lib.path("/folders"), Some(&ana.cookie)).await;
    assert_eq!(list.body, json!([]), "subfolders went with it");
}

#[sqlx::test]
async fn folders_follow_the_workspace_rules(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let vera = app.register("Vera Viewer").await;
    let theo = app.register("Theo Tester").await;
    let outsider = app.register("Otto Outsider").await;
    app.add_member(&ana, &vera, "viewer").await;
    app.add_member(&ana, &theo, "tester").await;
    let lib = app.library(&ana, "CHK").await;
    let folder = app.create_folder(&ana, &lib, "Cart", None).await;

    let read = app.get(&lib.path("/folders"), Some(&vera.cookie)).await;
    assert_eq!(read.status, StatusCode::OK);

    let viewer_create = app
        .post(
            &lib.path("/folders"),
            json!({ "name": "X" }),
            Some(&vera.cookie),
        )
        .await;
    let viewer_delete = app
        .delete(&lib.path(&format!("/folders/{folder}")), Some(&vera.cookie))
        .await;
    let viewer_rename = app
        .patch(
            &lib.path(&format!("/folders/{folder}")),
            json!({ "name": "Basket" }),
            Some(&vera.cookie),
        )
        .await;
    let viewer_move = app
        .post(
            &lib.path(&format!("/folders/{folder}/move")),
            json!({ "parent_id": null, "position": 0 }),
            Some(&vera.cookie),
        )
        .await;
    for response in [viewer_create, viewer_delete, viewer_rename, viewer_move] {
        assert_eq!(response.status, StatusCode::FORBIDDEN, "{}", response.body);
    }

    let tester_create = app
        .post(
            &lib.path("/folders"),
            json!({ "name": "X" }),
            Some(&theo.cookie),
        )
        .await;
    assert_eq!(tester_create.status, StatusCode::CREATED);

    let outsider_read = app.get(&lib.path("/folders"), Some(&outsider.cookie)).await;
    assert_eq!(outsider_read.status, StatusCode::NOT_FOUND);
    let outsider_writes = [
        app.post(
            &lib.path("/folders"),
            json!({ "name": "X" }),
            Some(&outsider.cookie),
        )
        .await,
        app.patch(
            &lib.path(&format!("/folders/{folder}")),
            json!({ "name": "X" }),
            Some(&outsider.cookie),
        )
        .await,
        app.post(
            &lib.path(&format!("/folders/{folder}/move")),
            json!({ "parent_id": null }),
            Some(&outsider.cookie),
        )
        .await,
        app.delete(
            &lib.path(&format!("/folders/{folder}")),
            Some(&outsider.cookie),
        )
        .await,
    ];
    for response in outsider_writes {
        assert_eq!(response.status, StatusCode::NOT_FOUND, "{}", response.body);
    }

    // A project id from another workspace is not found either.
    let other = app.library(&outsider, "OUT").await;
    let mixed = format!(
        "/v1/workspaces/{}/projects/{}/folders",
        lib.workspace_id, other.project_id
    );
    let response = app.get(&mixed, Some(&ana.cookie)).await;
    assert_eq!(response.status, StatusCode::NOT_FOUND);
    assert_eq!(response.body["error"]["message"], "project not found");
    let write = app
        .post(&mixed, json!({ "name": "X" }), Some(&ana.cookie))
        .await;
    assert_eq!(write.status, StatusCode::NOT_FOUND);
    let import = app
        .post_raw(
            &mixed.replace("/folders", "/cases/import"),
            "text/csv",
            "Title\nX\n",
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(import.status, StatusCode::NOT_FOUND);

    let names = app.get(&lib.path("/folders"), Some(&ana.cookie)).await;
    let names: Vec<&str> = names
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Cart", "X"], "only the tester's folder was added");
}
