//! Evidence files: what may be uploaded, how downloads are served and who
//! may see or delete them.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use axum::http::{StatusCode, header};
use common::{TestApp, TestUser, three_step_case};
use serde_json::json;
use sqlx::PgPool;

/// The smallest valid PNG: one transparent pixel.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

struct Setup {
    app: TestApp,
    owner: TestUser,
    execution: String,
}

async fn setup_with(app: TestApp) -> Setup {
    let owner = app.register("Olga Owner").await;
    let lib = app.library(&owner, "CHK").await;
    let case = app
        .create_case(&owner, &lib, three_step_case("Checkout"))
        .await;
    let cycle = app.create_cycle(&owner, &lib, "Smoke").await;
    let ids = app
        .add_to_cycle(&owner, &lib, &cycle, &[case["id"].as_str().unwrap()])
        .await;
    let execution = lib.path(&format!("/executions/{}", ids[0]));
    Setup {
        app,
        owner,
        execution,
    }
}

async fn setup(db: PgPool) -> Setup {
    setup_with(TestApp::new(db)).await
}

impl Setup {
    fn evidence_path(&self) -> String {
        format!("{}/evidence", self.execution)
    }

    async fn upload(
        &self,
        user: &TestUser,
        name: &str,
        bytes: &[u8],
        step: Option<i32>,
    ) -> common::TestResponse {
        self.app
            .upload(&self.evidence_path(), name, bytes, step, Some(&user.cookie))
            .await
    }

    async fn member(&self, name: &str, role: &str) -> TestUser {
        let user = self.app.register(name).await;
        self.app.add_member(&self.owner, &user, role).await;
        user
    }
}

#[sqlx::test]
async fn an_image_is_stored_and_served_inline(db: PgPool) {
    let s = setup(db).await;
    let uploaded = s
        .upload(&s.owner, "../../Checkout error.png", PNG, Some(2))
        .await;
    assert_eq!(uploaded.status, StatusCode::CREATED, "{}", uploaded.body);
    assert_eq!(uploaded.body["filename"], "Checkout error.png");
    assert_eq!(uploaded.body["content_type"], "image/png");
    assert_eq!(uploaded.body["is_image"], true);
    assert_eq!(uploaded.body["size_bytes"], PNG.len());
    assert_eq!(uploaded.body["step_position"], 2);
    assert_eq!(uploaded.body["attempt"], 1);
    assert_eq!(uploaded.body["sha256"].as_str().unwrap().len(), 64);
    assert_eq!(s.app.storage.len(), 1);

    // The player lists it, and uploading started the first attempt.
    let detail = s.app.get(&s.execution, Some(&s.owner.cookie)).await;
    assert_eq!(detail.body["evidence"][0]["id"], uploaded.body["id"]);
    assert_eq!(detail.body["run"]["attempt"], 1);

    let url = uploaded.body["url"].as_str().unwrap();
    let download = s.app.get(url, Some(&s.owner.cookie)).await;
    assert_eq!(download.status, StatusCode::OK);
    assert_eq!(download.content_type.as_deref(), Some("image/png"));
    let disposition = download.content_disposition.unwrap();
    assert!(disposition.starts_with("inline;"), "{disposition}");
    assert!(disposition.contains("Checkout error.png"), "{disposition}");
    assert_eq!(download.headers["x-content-type-options"], "nosniff");
    let csp = download.headers[header::CONTENT_SECURITY_POLICY]
        .to_str()
        .unwrap();
    assert!(csp.contains("default-src 'none'"), "{csp}");
    assert!(csp.contains("sandbox"), "{csp}");
    assert!(
        download.headers[header::CACHE_CONTROL]
            .to_str()
            .unwrap()
            .starts_with("private")
    );
    assert!(
        s.app
            .audit_actions()
            .await
            .contains(&"evidence.uploaded".to_owned())
    );
}

#[sqlx::test]
async fn other_files_are_downloads_with_the_sniffed_type(db: PgPool) {
    let s = setup(db).await;
    // HTML is plain text as far as we are concerned: it is never served as
    // a page, so a script in it cannot run on our origin.
    let page = s
        .upload(
            &s.owner,
            "report.html",
            b"<html><script>alert(document.cookie)</script></html>",
            None,
        )
        .await;
    assert_eq!(page.status, StatusCode::CREATED, "{}", page.body);
    assert_eq!(page.body["content_type"], "text/plain; charset=utf-8");
    assert_eq!(page.body["is_image"], false);
    assert!(page.body["step_position"].is_null());

    let download = s
        .app
        .get(page.body["url"].as_str().unwrap(), Some(&s.owner.cookie))
        .await;
    assert_eq!(
        download.content_type.as_deref(),
        Some("text/plain; charset=utf-8")
    );
    assert!(
        download
            .content_disposition
            .unwrap()
            .starts_with("attachment;")
    );
    assert_eq!(download.headers["x-content-type-options"], "nosniff");

    let json = s
        .upload(&s.owner, "response.txt", br#"{"error":"timeout"}"#, None)
        .await;
    assert_eq!(json.body["content_type"], "application/json");
    let pdf = s
        .upload(&s.owner, "receipt", b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n", None)
        .await;
    assert_eq!(pdf.body["content_type"], "application/pdf");
    assert_eq!(pdf.body["filename"], "receipt");
}

#[sqlx::test]
async fn a_disguised_file_is_rejected(db: PgPool) {
    let s = setup(db).await;
    // A Windows executable named like a screenshot.
    let exe = [b"MZ\x90\x00\x03\x00\x00\x00".as_slice(), &[0_u8; 64]].concat();
    let rejected = s.upload(&s.owner, "screenshot.png", &exe, None).await;
    assert_eq!(rejected.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(rejected.error_code(), "unsupported_media_type");

    // Binary junk and an empty file fare no better.
    let junk = s
        .upload(&s.owner, "dump.log", &[0x00, 0x01, 0x02, 0xFF], None)
        .await;
    assert_eq!(junk.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let empty = s.upload(&s.owner, "empty.txt", b"", None).await;
    assert_eq!(empty.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(s.app.storage.is_empty());
}

#[sqlx::test]
async fn files_over_the_cap_are_rejected(db: PgPool) {
    let mut config = common::config();
    config.evidence_max_bytes = 1024;
    let s = setup_with(TestApp::with_config(db, config)).await;

    let at_cap = s.upload(&s.owner, "a.log", &[b'a'; 1024], None).await;
    assert_eq!(at_cap.status, StatusCode::CREATED, "{}", at_cap.body);
    let over = s.upload(&s.owner, "b.log", &[b'a'; 1025], None).await;
    assert_eq!(over.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(over.error_code(), "payload_too_large");
    assert_eq!(s.app.storage.len(), 1);
}

#[sqlx::test]
async fn malformed_forms_are_rejected(db: PgPool) {
    let s = setup(db).await;
    let not_multipart = s
        .app
        .post(
            &s.evidence_path(),
            json!({ "file": "x" }),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(not_multipart.status, StatusCode::BAD_REQUEST);
    let missing_step = s.upload(&s.owner, "a.png", PNG, Some(9)).await;
    assert_eq!(missing_step.status, StatusCode::NOT_FOUND);
    assert!(s.app.storage.is_empty());
}

#[sqlx::test]
async fn evidence_of_another_workspace_is_not_found(db: PgPool) {
    let s = setup(db).await;
    let uploaded = s.upload(&s.owner, "a.png", PNG, None).await;
    let url = uploaded.body["url"].as_str().unwrap().to_owned();
    let evidence_id = uploaded.body["id"].as_str().unwrap();

    let stranger = s.app.register("Sam Stranger").await;
    let direct = s.app.get(&url, Some(&stranger.cookie)).await;
    assert_eq!(direct.status, StatusCode::NOT_FOUND);

    // Their own workspace and project with our ids: still nothing.
    let theirs = s.app.library(&stranger, "OWN").await;
    let execution_id = s.execution.rsplit('/').next().unwrap();
    let swapped = s
        .app
        .get(
            &theirs.path(&format!(
                "/executions/{execution_id}/evidence/{evidence_id}"
            )),
            Some(&stranger.cookie),
        )
        .await;
    assert_eq!(swapped.status, StatusCode::NOT_FOUND);
    let upload = s.upload(&stranger, "b.png", PNG, None).await;
    assert_eq!(upload.status, StatusCode::NOT_FOUND);

    let anonymous = s.app.get(&url, None).await;
    assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);

    // A viewer of the workspace may look at it.
    let viewer = s.member("Vera Viewer", "viewer").await;
    let seen = s.app.get(&url, Some(&viewer.cookie)).await;
    assert_eq!(seen.status, StatusCode::OK);
}

#[sqlx::test]
async fn who_may_upload_and_delete(db: PgPool) {
    let s = setup(db).await;
    let viewer = s.member("Vera Viewer", "viewer").await;
    let tester = s.member("Theo Tester", "tester").await;
    let other_tester = s.member("Tina Tester", "tester").await;
    let lead = s.member("Lena Lead", "lead").await;

    let refused = s.upload(&viewer, "a.png", PNG, None).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);

    let mine = s.upload(&tester, "a.png", PNG, None).await;
    assert_eq!(mine.status, StatusCode::CREATED, "{}", mine.body);
    assert_eq!(mine.body["uploaded_by"]["name"], "Theo Tester");
    let url = mine.body["url"].as_str().unwrap();

    let not_theirs = s.app.delete(url, Some(&other_tester.cookie)).await;
    assert_eq!(not_theirs.status, StatusCode::FORBIDDEN);
    let own = s.app.delete(url, Some(&tester.cookie)).await;
    assert_eq!(own.status, StatusCode::NO_CONTENT);
    assert!(s.app.storage.is_empty());
    let gone = s.app.get(url, Some(&tester.cookie)).await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);

    let again = s.upload(&tester, "b.png", PNG, None).await;
    let by_lead = s
        .app
        .delete(again.body["url"].as_str().unwrap(), Some(&lead.cookie))
        .await;
    assert_eq!(by_lead.status, StatusCode::NO_CONTENT);
    assert!(
        s.app
            .audit_actions()
            .await
            .contains(&"evidence.deleted".to_owned())
    );
}

#[sqlx::test]
async fn removing_an_execution_removes_its_files(db: PgPool) {
    let s = setup(db).await;
    s.upload(&s.owner, "a.png", PNG, Some(1)).await;
    s.upload(&s.owner, "b.log", b"log line", None).await;
    assert_eq!(s.app.storage.len(), 2);

    let removed = s
        .app
        .delete(
            &format!("{}?force=true", s.execution),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT);
    assert!(s.app.storage.is_empty());
    let rows: i64 = sqlx::query_scalar("select count(*) from evidence_files")
        .fetch_one(&s.app.db)
        .await
        .unwrap();
    assert_eq!(rows, 0);
}
