//! Confluence client methods against a wiremock server shaped like the
//! documented Confluence Cloud REST v2 API.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{api, setup};
use qa_hub_atlassian::Error;
use serde_json::json;
use wiremock::ResponseTemplate;
use wiremock::matchers::{body_json, query_param, query_param_is_missing};

fn page_json(version: u32, body: &str) -> serde_json::Value {
    json!({
        "id": "98765",
        "status": "current",
        "title": "Release 2.3 test report",
        "spaceId": "65538",
        "parentId": "12345",
        "parentType": "page",
        "authorId": "5b10a",
        "createdAt": "2026-12-01T12:00:00.000Z",
        "version": { "createdAt": "2026-12-02T12:00:00.000Z", "message": "", "number": version, "minorEdit": false, "authorId": "5b10a" },
        "body": { "storage": { "representation": "storage", "value": body } },
        "_links": {
            "editui": "/pages/resumedraft.action?draftId=98765",
            "webui": "/spaces/QA/pages/98765/Release+2.3+test+report",
            "tinyui": "/x/AbC",
            "base": "https://acme.atlassian.net/wiki"
        }
    })
}

#[tokio::test]
async fn list_spaces_follows_the_cursor() {
    let (server, client) = setup().await;
    api("GET", "/wiki/api/v2/spaces")
        .and(query_param("limit", "250"))
        .and(query_param_is_missing("cursor"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "results": [
                { "id": "65538", "key": "QA", "name": "Quality", "type": "global", "status": "current" },
                { "id": "65539", "key": "~5b10a", "name": "Quinn", "type": "personal", "status": "current" }
            ],
            "_links": { "next": "/wiki/api/v2/spaces?cursor=eyJpZCI6IjY1NTM5In0%3D&limit=250", "base": "https://acme.atlassian.net/wiki" }
        })))
        .expect(1)
        .mount(&server)
        .await;
    api("GET", "/wiki/api/v2/spaces")
        .and(query_param("cursor", "eyJpZCI6IjY1NTM5In0="))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "results": [{ "id": "65540", "key": "DEV", "name": "Development" }],
            "_links": { "base": "https://acme.atlassian.net/wiki" }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let spaces = client.confluence().list_spaces().await.unwrap();
    let keys: Vec<&str> = spaces.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(keys, ["QA", "~5b10a", "DEV"]);
    assert_eq!(spaces[1].kind.as_deref(), Some("personal"));
    assert_eq!(spaces[2].status, None);
}

#[tokio::test]
async fn get_page_reads_storage_body_and_version() {
    let (server, client) = setup().await;
    api("GET", "/wiki/api/v2/pages/98765")
        .and(query_param("body-format", "storage"))
        .respond_with(ResponseTemplate::new(200).set_body_json(page_json(3, "<p>Hello</p>")))
        .expect(1)
        .mount(&server)
        .await;

    let page = client.confluence().get_page("98765").await.unwrap();
    assert_eq!(page.id, "98765");
    assert_eq!(page.title, "Release 2.3 test report");
    assert_eq!(page.space_id, "65538");
    assert_eq!(page.parent_id.as_deref(), Some("12345"));
    assert_eq!(page.status, "current");
    assert_eq!(page.version, 3);
    assert_eq!(page.body_storage.as_deref(), Some("<p>Hello</p>"));
    assert_eq!(
        page.url.as_deref(),
        Some("https://acme.atlassian.net/wiki/spaces/QA/pages/98765/Release+2.3+test+report")
    );
}

#[tokio::test]
async fn create_page_under_a_parent() {
    let (server, client) = setup().await;
    api("POST", "/wiki/api/v2/pages")
        .and(body_json(json!({
            "spaceId": "65538",
            "status": "current",
            "title": "Release 2.3 test report",
            "parentId": "12345",
            "body": { "representation": "storage", "value": "<p>Hello</p>" }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(page_json(1, "<p>Hello</p>")))
        .expect(1)
        .mount(&server)
        .await;

    let page = client
        .confluence()
        .create_page(
            "65538",
            Some("12345"),
            "Release 2.3 test report",
            "<p>Hello</p>",
        )
        .await
        .unwrap();
    assert_eq!(page.version, 1);
}

#[tokio::test]
async fn create_page_at_the_space_root_sends_no_parent() {
    let (server, client) = setup().await;
    api("POST", "/wiki/api/v2/pages")
        .and(body_json(json!({
            "spaceId": "65538",
            "status": "current",
            "title": "Root page",
            "body": { "representation": "storage", "value": "<p>x</p>" }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(page_json(1, "<p>x</p>")))
        .expect(1)
        .mount(&server)
        .await;

    client
        .confluence()
        .create_page("65538", None, "Root page", "<p>x</p>")
        .await
        .unwrap();
}

#[tokio::test]
async fn update_page_sends_the_next_version() {
    let (server, client) = setup().await;
    api("PUT", "/wiki/api/v2/pages/98765")
        .and(body_json(json!({
            "id": "98765",
            "status": "current",
            "title": "Release 2.3 test report",
            "body": { "representation": "storage", "value": "<p>v4</p>" },
            "version": { "number": 4, "message": "Updated by QA Hub" }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(page_json(4, "<p>v4</p>")))
        .expect(1)
        .mount(&server)
        .await;

    let page = client
        .confluence()
        .update_page("98765", "Release 2.3 test report", "<p>v4</p>", 3)
        .await
        .unwrap();
    assert_eq!(page.version, 4);
}

#[tokio::test]
async fn update_page_version_conflict_is_typed() {
    let (server, client) = setup().await;
    api("PUT", "/wiki/api/v2/pages/98765")
        .respond_with(ResponseTemplate::new(409).set_body_json(json!({
            "errors": [{
                "status": 409, "code": "CONFLICT",
                "title": "Version must be incremented on update. Current version is: 5",
                "detail": null
            }]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let error = client
        .confluence()
        .update_page("98765", "T", "<p/>", 3)
        .await
        .unwrap_err();
    match error {
        Error::Conflict { messages } => {
            assert_eq!(
                messages,
                ["Version must be incremented on update. Current version is: 5"]
            );
        }
        other => panic!("expected Conflict, got {other:?}"),
    }
}

#[tokio::test]
async fn find_page_by_title_filters_by_space_and_title() {
    let (server, client) = setup().await;
    api("GET", "/wiki/api/v2/pages")
        .and(query_param("space-id", "65538"))
        .and(query_param("title", "Release 2.3 test report"))
        .and(query_param("status", "current"))
        .and(query_param("body-format", "storage"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "results": [page_json(7, "<p>found</p>")],
            "_links": {}
        })))
        .expect(1)
        .mount(&server)
        .await;
    api("GET", "/wiki/api/v2/pages")
        .and(query_param("title", "Missing & odd ?title"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "results": [], "_links": {} })),
        )
        .expect(1)
        .mount(&server)
        .await;

    let confluence = client.confluence();
    let page = confluence
        .find_page_by_title("65538", "Release 2.3 test report")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(page.version, 7);
    assert_eq!(page.body_storage.as_deref(), Some("<p>found</p>"));

    let missing = confluence
        .find_page_by_title("65538", "Missing & odd ?title")
        .await
        .unwrap();
    assert_eq!(missing, None);
}

#[tokio::test]
async fn maps_confluence_error_responses() {
    let (server, client) = setup().await;
    api("GET", "/wiki/api/v2/pages/1")
        .respond_with(ResponseTemplate::new(404).set_body_json(json!({
            "errors": [{ "status": 404, "code": "NOT_FOUND", "title": "Not Found", "detail": null }]
        })))
        .mount(&server)
        .await;
    api("POST", "/wiki/api/v2/pages")
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "errors": [{
                "status": 400, "code": "INVALID_REQUEST_PARAMETER",
                "title": "A page with this title already exists",
                "detail": "A page already exists with the same TITLE in this space"
            }]
        })))
        .mount(&server)
        .await;
    api("GET", "/wiki/api/v2/spaces")
        .respond_with(ResponseTemplate::new(403).set_body_json(json!({
            "statusCode": 403, "message": "Current user not permitted to use Confluence"
        })))
        .mount(&server)
        .await;

    let confluence = client.confluence();
    match confluence.get_page("1").await.unwrap_err() {
        Error::NotFound { messages } => assert_eq!(messages, ["Not Found"]),
        other => panic!("expected NotFound, got {other:?}"),
    }
    match confluence
        .create_page("65538", None, "Dup", "<p/>")
        .await
        .unwrap_err()
    {
        Error::Validation { messages, .. } => assert_eq!(
            messages,
            [
                "A page with this title already exists: A page already exists with the same TITLE in this space"
            ]
        ),
        other => panic!("expected Validation, got {other:?}"),
    }
    match confluence.list_spaces().await.unwrap_err() {
        Error::Forbidden { messages } => {
            assert_eq!(messages, ["Current user not permitted to use Confluence"]);
        }
        other => panic!("expected Forbidden, got {other:?}"),
    }
}
