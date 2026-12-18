//! CSV export and all-or-nothing import of test cases.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use axum::http::StatusCode;
use common::{Library, TestApp, TestUser};
use serde_json::json;
use sqlx::PgPool;

const HEADER: &str = "Key,Folder,Title,Objective,Precondition,Priority,Status,Type,Automation,Labels,Step,Test Data,Expected,Links";

async fn import(
    app: &TestApp,
    user: &TestUser,
    lib: &Library,
    csv: &str,
    dry_run: bool,
) -> common::TestResponse {
    app.post_raw(
        &lib.path(&format!("/cases/import?dry_run={dry_run}")),
        "text/csv",
        csv.to_owned(),
        Some(&user.cookie),
    )
    .await
}

async fn case_count(app: &TestApp) -> i64 {
    sqlx::query_scalar("select count(*) from test_cases")
        .fetch_one(&app.db)
        .await
        .unwrap()
}

fn good_file() -> String {
    [
        HEADER,
        ",Payment/Pix,Pix QR code expires,Unpaid orders are cancelled,,High,Ready,E2E,To automate,pix;payments,Pay with Pix,,A QR code is shown,PAY-412 | Pix payments",
        ",,,,,,,,,,Wait 30 minutes,clock +30 min,The QR code expires,",
        ",Cart,Cart keeps items after login,,,Low,,,,cart,Add an item,SKU 123,Cart shows 1 item,",
    ]
    .join("\n")
}

#[sqlx::test]
async fn a_dry_run_reports_without_writing(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;

    let report = import(&app, &ana, &lib, &good_file(), true).await;

    assert_eq!(report.status, StatusCode::OK, "{}", report.body);
    assert_eq!(report.body["dry_run"], true);
    assert_eq!(report.body["applied"], false);
    assert_eq!(report.body["created"], 2);
    assert_eq!(report.body["errors"], json!([]));
    assert_eq!(
        report.body["folders_created"],
        json!(["Payment", "Payment/Pix", "Cart"])
    );
    assert_eq!(report.body["rows"][0]["row"], 2);
    assert_eq!(report.body["rows"][0]["steps"], 2);
    assert_eq!(report.body["rows"][0]["folder"], "Payment/Pix");
    assert_eq!(report.body["rows"][1]["row"], 4);
    assert_eq!(case_count(&app).await, 0);
    let folders = app.get(&lib.path("/folders"), Some(&ana.cookie)).await;
    assert_eq!(folders.body, json!([]));
}

#[sqlx::test]
async fn a_file_with_one_bad_row_imports_nothing(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;
    let file = format!("{}\n,,Bad priority,,,Urgent,,,,,,,,", good_file());

    let report = import(&app, &ana, &lib, &file, false).await;

    assert_eq!(report.status, StatusCode::OK);
    assert_eq!(report.body["applied"], false);
    assert_eq!(
        report.body["errors"],
        json!([{
            "row": 5,
            "column": "Priority",
            "message": "\"Urgent\" is not one of: critical, high, medium, low"
        }])
    );
    assert_eq!(case_count(&app).await, 0);

    // Nothing was reserved either: the next case is still T1.
    let case = app
        .create_case(&ana, &lib, json!({ "title": "First" }))
        .await;
    assert_eq!(case["key"], "CHK-T1");
}

#[sqlx::test]
async fn an_import_creates_folders_and_cases(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;
    // An existing folder is reused, matching names ignoring case.
    app.create_folder(&ana, &lib, "payment", None).await;

    let report = import(&app, &ana, &lib, &good_file(), false).await;

    assert_eq!(report.body["applied"], true, "{}", report.body);
    assert_eq!(report.body["created"], 2);
    assert_eq!(
        report.body["folders_created"],
        json!(["payment/Pix", "Cart"]),
        "existing spelling kept"
    );
    assert_eq!(report.body["rows"][0]["key"], "CHK-T1");
    assert_eq!(report.body["rows"][1]["key"], "CHK-T2");

    let case = app.get(&lib.path("/cases/CHK-T1"), Some(&ana.cookie)).await;
    assert_eq!(case.body["source"], "import");
    assert_eq!(case.body["source_meta"]["csv_row"], 2);
    assert_eq!(case.body["type"], "e2e");
    assert_eq!(case.body["automation"], "to_automate");
    assert_eq!(case.body["labels"], json!(["pix", "payments"]));
    assert_eq!(case.body["steps"][1]["test_data"], "clock +30 min");
    assert_eq!(
        case.body["links"],
        json!([{ "kind": "jira_issue", "ref": "PAY-412", "title": "Pix payments" }])
    );
    let history = app
        .get(&lib.path("/cases/CHK-T1/versions"), Some(&ana.cookie))
        .await;
    assert_eq!(history.body[0]["change"], "imported");

    let folders = app.get(&lib.path("/folders"), Some(&ana.cookie)).await;
    let names: Vec<&str> = folders
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap())
        .collect();
    assert_eq!(names.len(), 3);
    assert!(names.contains(&"Pix") && names.contains(&"Cart"));
    assert!(
        app.audit_actions()
            .await
            .contains(&"test_cases.imported".to_owned())
    );
}

#[sqlx::test]
async fn export_then_import_round_trips_and_keys_update_cases(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;
    import(&app, &ana, &lib, &good_file(), false).await;

    let export = app
        .get(&lib.path("/cases/export?sort=key"), Some(&ana.cookie))
        .await;
    assert_eq!(export.status, StatusCode::OK);
    assert_eq!(
        export.content_type.as_deref(),
        Some("text/csv; charset=utf-8")
    );
    assert_eq!(
        export.content_disposition.as_deref(),
        Some("attachment; filename=\"CHK-test-cases.csv\"")
    );
    let csv = export.text.trim_start_matches('\u{feff}');
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[0], HEADER);
    assert!(
        lines[1].starts_with("CHK-T1,Payment/Pix,Pix QR code expires,"),
        "{csv}"
    );
    assert!(lines[2].starts_with(",,,,,,,,,,Wait 30 minutes,"), "{csv}");
    assert!(lines[3].starts_with("CHK-T2,Cart,"), "{csv}");

    // The same file again changes nothing.
    let again = import(&app, &ana, &lib, &export.text, false).await;
    assert_eq!(again.body["applied"], true, "{}", again.body);
    assert_eq!(again.body["unchanged"], 2);
    assert_eq!(again.body["created"], 0);

    // A key updates its case; a column missing from the file keeps its value.
    let edit = "Key,Priority\nCHK-T2,Critical\nMOB-T7,Low\n";
    let report = import(&app, &ana, &lib, edit, false).await;
    assert_eq!(
        report.body["errors"][0]["column"], "Title",
        "MOB-T7 is new and has no title"
    );
    let edit = "Key,Title,Priority\nCHK-T2,,Critical\nMOB-T7,From mobile,Low\n";
    let report = import(&app, &ana, &lib, edit, false).await;
    assert_eq!(report.body["applied"], true, "{}", report.body);
    assert_eq!(report.body["updated"], 1);
    assert_eq!(report.body["created"], 1);

    let updated = app.get(&lib.path("/cases/CHK-T2"), Some(&ana.cookie)).await;
    assert_eq!(updated.body["priority"], "critical");
    assert_eq!(
        updated.body["title"], "Cart keeps items after login",
        "empty title kept"
    );
    assert_eq!(
        updated.body["steps"].as_array().unwrap().len(),
        1,
        "no step columns, steps kept"
    );
    assert_eq!(updated.body["version"], 2);
    let created = app.get(&lib.path("/cases/CHK-T3"), Some(&ana.cookie)).await;
    assert_eq!(created.body["source_meta"]["original_key"], "MOB-T7");

    // Filters apply to the export.
    let filtered = app
        .get(&lib.path("/cases/export?priority=low"), Some(&ana.cookie))
        .await;
    let rows: Vec<&str> = filtered.text.lines().skip(1).collect();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].starts_with("CHK-T3,"));
}

#[sqlx::test]
async fn duplicate_keys_in_one_file_are_an_error(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;
    app.create_case(&ana, &lib, json!({ "title": "One" })).await;

    let report = import(&app, &ana, &lib, "Key,Title\nCHK-T1,A\nchk-t1,B\n", false).await;

    let errors = &report.body["errors"];
    assert_eq!(errors[0]["row"], 3);
    assert_eq!(errors[0]["message"], "CHK-T1 is also on row 2");
    assert_eq!(report.body["applied"], false);
}

#[sqlx::test]
async fn the_upload_must_be_csv_and_small(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let lib = app.library(&ana, "CHK").await;

    let json_body = app
        .post(
            &lib.path("/cases/import"),
            json!({ "csv": "Title\nX" }),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(json_body.status, StatusCode::BAD_REQUEST);

    let mut big = String::from("Title\n");
    while big.len() <= 2 * 1024 * 1024 {
        big.push_str(&"x".repeat(200));
        big.push('\n');
    }
    let too_big = app
        .post_raw(
            &lib.path("/cases/import"),
            "text/csv",
            big,
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(too_big.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(too_big.error_code(), "payload_too_large");

    let empty = import(&app, &ana, &lib, "", false).await;
    assert_eq!(empty.body["errors"][0]["message"], "the file is empty");
}
