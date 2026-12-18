//! Jira client methods against a wiremock server shaped like the
//! documented Jira Cloud REST v3 API.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{api, setup};
use qa_hub_atlassian::Error;
use qa_hub_atlassian::adf::{doc, paragraph, text};
use qa_hub_atlassian::jira::{CreateIssue, IdOrName, PageRequest, StatusCategory};
use serde_json::{Map, json};
use wiremock::ResponseTemplate;
use wiremock::matchers::{body_json, body_partial_json, header, header_regex, query_param};

#[tokio::test]
async fn myself_authenticates_and_decodes_the_user() {
    let (server, client) = setup().await;
    api("GET", "/rest/api/3/myself")
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "self": "https://acme.atlassian.net/rest/api/3/user?accountId=5b10a",
            "accountId": "5b10a",
            "accountType": "atlassian",
            "emailAddress": "qa@example.com",
            "displayName": "Quinn Tester",
            "active": true,
            "timeZone": "America/Sao_Paulo"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let me = client.jira().myself().await.unwrap();
    assert_eq!(me.account_id, "5b10a");
    assert_eq!(me.display_name, "Quinn Tester");
    assert_eq!(me.email_address.as_deref(), Some("qa@example.com"));
    assert!(me.active);
    assert_eq!(me.time_zone.as_deref(), Some("America/Sao_Paulo"));
}

#[tokio::test]
async fn list_projects_follows_every_page() {
    let (server, client) = setup().await;
    api("GET", "/rest/api/3/project/search")
        .and(query_param("startAt", "0"))
        .and(query_param("maxResults", "50"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "startAt": 0, "maxResults": 50, "total": 3, "isLast": false,
            "values": [
                { "id": "10000", "key": "APP", "name": "App", "projectTypeKey": "software", "simplified": false },
                { "id": "10001", "key": "QA", "name": "Quality", "projectTypeKey": "software", "simplified": true }
            ]
        })))
        .expect(1)
        .mount(&server)
        .await;
    api("GET", "/rest/api/3/project/search")
        .and(query_param("startAt", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "startAt": 2, "maxResults": 50, "total": 3, "isLast": true,
            "values": [{ "id": "10002", "key": "WEB", "name": "Web" }]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let projects = client.jira().list_projects().await.unwrap();
    let keys: Vec<&str> = projects.iter().map(|p| p.key.as_str()).collect();
    assert_eq!(keys, ["APP", "QA", "WEB"]);
    assert_eq!(projects[1].simplified, Some(true));
    assert_eq!(projects[2].project_type_key, None);
}

#[tokio::test]
async fn issue_types_reads_the_createmeta_endpoint() {
    let (server, client) = setup().await;
    api("GET", "/rest/api/3/issue/createmeta/QA/issuetypes")
        .and(query_param("startAt", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "startAt": 0, "maxResults": 50, "total": 2,
            "issueTypes": [
                { "id": "10004", "name": "Bug", "description": "A problem", "subtask": false, "hierarchyLevel": 0 },
                { "id": "10005", "name": "Sub-task", "subtask": true, "hierarchyLevel": -1 }
            ]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let types = client.jira().issue_types("QA").await.unwrap();
    assert_eq!(types.len(), 2);
    assert_eq!(types[0].name, "Bug");
    assert_eq!(types[0].description.as_deref(), Some("A problem"));
    assert!(types[1].subtask);
    assert_eq!(types[1].hierarchy_level, Some(-1));
}

#[tokio::test]
async fn create_issue_sends_the_documented_body() {
    let (server, client) = setup().await;
    let description = doc(vec![paragraph(vec![text("Checkout fails")])]);
    api("POST", "/rest/api/3/issue")
        .and(header("content-type", "application/json"))
        .and(body_json(json!({
            "fields": {
                "project": { "key": "QA" },
                "issuetype": { "name": "Bug" },
                "summary": "Pix payment fails",
                "description": {
                    "type": "doc", "version": 1,
                    "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Checkout fails" }] }]
                },
                "labels": ["qa-hub", "regression"],
                "priority": { "name": "High" }
            }
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({
            "id": "10042", "key": "QA-7", "self": "https://acme.atlassian.net/rest/api/3/issue/10042"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let created = client
        .jira()
        .create_issue(&CreateIssue {
            project_key: "QA".into(),
            issue_type: IdOrName::Name("Bug".into()),
            summary: "Pix payment fails".into(),
            description,
            labels: vec!["qa-hub".into(), "regression".into()],
            priority: Some(IdOrName::Name("High".into())),
            extra_fields: Map::new(),
        })
        .await
        .unwrap();
    assert_eq!(created.id, "10042");
    assert_eq!(created.key, "QA-7");
    assert_eq!(created.url, format!("{}/browse/QA-7", server.uri()));
}

#[tokio::test]
async fn create_issue_merges_extra_fields_and_keeps_typed_fields() {
    let (server, client) = setup().await;
    api("POST", "/rest/api/3/issue")
        .and(body_partial_json(json!({
            "fields": {
                "project": { "key": "QA" },
                "issuetype": { "id": "10004" },
                "summary": "typed wins",
                "customfield_10020": 42,
                "components": [{ "name": "checkout" }]
            }
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({ "id": "1", "key": "QA-1" })))
        .expect(1)
        .mount(&server)
        .await;

    let mut extra = Map::new();
    extra.insert("customfield_10020".into(), json!(42));
    extra.insert("components".into(), json!([{ "name": "checkout" }]));
    extra.insert("summary".into(), json!("extra loses"));
    client
        .jira()
        .create_issue(&CreateIssue {
            project_key: "QA".into(),
            issue_type: IdOrName::Id("10004".into()),
            summary: "typed wins".into(),
            description: doc(vec![]),
            labels: vec![],
            priority: None,
            extra_fields: extra,
        })
        .await
        .unwrap();

    let requests = server.received_requests().await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert!(body["fields"].get("labels").is_none());
    assert!(body["fields"].get("priority").is_none());
}

#[tokio::test]
async fn create_issue_rejects_an_empty_summary_without_calling_jira() {
    let (server, client) = setup().await;
    let error = client
        .jira()
        .create_issue(&CreateIssue {
            project_key: "QA".into(),
            issue_type: IdOrName::Name("Bug".into()),
            summary: "  ".into(),
            description: doc(vec![]),
            labels: vec![],
            priority: None,
            extra_fields: Map::new(),
        })
        .await
        .unwrap_err();
    assert!(matches!(error, Error::InvalidInput(_)));
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn get_issue_maps_the_fields_qa_hub_shows() {
    let (server, client) = setup().await;
    api("GET", "/rest/api/3/issue/QA-7")
        .and(query_param("fields", "summary,status,issuetype,priority,assignee"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "10042", "key": "QA-7",
            "self": "https://acme.atlassian.net/rest/api/3/issue/10042",
            "fields": {
                "summary": "Pix payment fails",
                "status": {
                    "name": "Em andamento", "id": "3",
                    "statusCategory": { "id": 4, "key": "indeterminate", "name": "In Progress", "colorName": "yellow" }
                },
                "issuetype": { "id": "10004", "name": "Bug", "subtask": false },
                "priority": { "id": "2", "name": "High" },
                "assignee": { "accountId": "5b10a", "displayName": "Quinn Tester" }
            }
        })))
        .expect(1)
        .mount(&server)
        .await;
    api("GET", "/rest/api/3/issue/QA-8")
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "10043", "key": "QA-8",
            "fields": {
                "summary": "Unassigned",
                "status": { "name": "Done", "statusCategory": { "key": "done", "name": "Done" } },
                "issuetype": { "name": "Task" },
                "priority": null,
                "assignee": null
            }
        })))
        .mount(&server)
        .await;

    let issue = client.jira().get_issue("QA-7").await.unwrap();
    assert_eq!(issue.summary, "Pix payment fails");
    assert_eq!(issue.status.name, "Em andamento");
    assert_eq!(issue.status.category, StatusCategory::InProgress);
    assert_eq!(issue.issue_type, "Bug");
    assert_eq!(issue.priority.as_deref(), Some("High"));
    assert_eq!(issue.assignee.as_deref(), Some("Quinn Tester"));
    assert_eq!(issue.url, format!("{}/browse/QA-7", server.uri()));

    let done = client.jira().get_issue("QA-8").await.unwrap();
    assert_eq!(done.status.category, StatusCategory::Done);
    assert_eq!(done.priority, None);
    assert_eq!(done.assignee, None);
}

#[tokio::test]
async fn issue_keys_are_encoded_as_one_path_segment() {
    let (server, client) = setup().await;
    let _ = client.jira().get_issue("QA-1/../../myself").await;
    let requests = server.received_requests().await.unwrap();
    assert_eq!(
        requests[0].url.path(),
        "/rest/api/3/issue/QA-1%2F..%2F..%2Fmyself"
    );
}

#[tokio::test]
async fn search_issues_uses_the_jql_endpoint_and_next_page_token() {
    let (server, client) = setup().await;
    api("POST", "/rest/api/3/search/jql")
        .and(body_json(json!({
            "jql": "project = QA AND labels = qa-hub",
            "fields": ["summary", "status"],
            "maxResults": 2
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "issues": [
                { "id": "1", "key": "QA-1", "fields": { "summary": "one" } },
                { "id": "2", "key": "QA-2", "fields": { "summary": "two" } }
            ],
            "nextPageToken": "tok-2",
            "isLast": false
        })))
        .expect(1)
        .mount(&server)
        .await;
    api("POST", "/rest/api/3/search/jql")
        .and(body_json(json!({
            "jql": "project = QA AND labels = qa-hub",
            "fields": ["summary", "status"],
            "maxResults": 2,
            "nextPageToken": "tok-2"
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "issues": [{ "id": "3", "key": "QA-3", "fields": { "summary": "three" } }],
            "isLast": true
        })))
        .expect(1)
        .mount(&server)
        .await;

    let jira = client.jira();
    let jql = "project = QA AND labels = qa-hub";
    let first = jira
        .search_issues(
            jql,
            &["summary", "status"],
            &PageRequest {
                token: None,
                max_results: 2,
            },
        )
        .await
        .unwrap();
    assert_eq!(first.issues.len(), 2);
    assert_eq!(first.issues[0].fields["summary"], "one");
    let token = first.next_page_token.unwrap();
    assert_eq!(token, "tok-2");

    let second = jira
        .search_issues(
            jql,
            &["summary", "status"],
            &PageRequest {
                token: Some(token),
                max_results: 2,
            },
        )
        .await
        .unwrap();
    assert_eq!(second.issues[0].key, "QA-3");
    assert_eq!(second.next_page_token, None);
}

#[tokio::test]
async fn search_all_issues_walks_pages_until_the_limit() {
    let (server, client) = setup().await;
    api("POST", "/rest/api/3/search/jql")
        .and(body_partial_json(json!({ "nextPageToken": "p2" })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "issues": [{ "id": "3", "key": "QA-3" }, { "id": "4", "key": "QA-4" }],
            "nextPageToken": "p3"
        })))
        .expect(1)
        .mount(&server)
        .await;
    api("POST", "/rest/api/3/search/jql")
        .and(body_partial_json(json!({ "jql": "project = QA" })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "issues": [{ "id": "1", "key": "QA-1" }, { "id": "2", "key": "QA-2" }],
            "nextPageToken": "p2"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let issues = client
        .jira()
        .search_all_issues("project = QA", &["summary"], 3)
        .await
        .unwrap();
    let keys: Vec<&str> = issues.iter().map(|i| i.key.as_str()).collect();
    assert_eq!(keys, ["QA-1", "QA-2", "QA-3"]);
}

#[tokio::test]
async fn add_attachment_posts_multipart_with_the_xsrf_header() {
    let (server, client) = setup().await;
    api("POST", "/rest/api/3/issue/QA-7/attachments")
        .and(header("x-atlassian-token", "no-check"))
        .and(header_regex(
            "content-type",
            "^multipart/form-data; boundary=.+$",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([{
            "id": "10100", "filename": "screenshot.png", "size": 8,
            "mimeType": "image/png",
            "content": "https://acme.atlassian.net/rest/api/3/attachment/content/10100"
        }])))
        .expect(1)
        .mount(&server)
        .await;

    let attachment = client
        .jira()
        .add_attachment(
            "QA-7",
            "screenshot.png",
            b"\x89PNG\r\n\x1a\n".to_vec(),
            "image/png",
        )
        .await
        .unwrap();
    assert_eq!(attachment.id, "10100");
    assert_eq!(attachment.mime_type.as_deref(), Some("image/png"));

    let requests = server.received_requests().await.unwrap();
    let body = &requests[0].body;
    let as_text = String::from_utf8_lossy(body);
    assert!(
        as_text
            .contains("Content-Disposition: form-data; name=\"file\"; filename=\"screenshot.png\""),
        "{as_text}"
    );
    assert!(as_text.contains("Content-Type: image/png"), "{as_text}");
    assert!(body.windows(8).any(|w| w == b"\x89PNG\r\n\x1a\n"));
}

#[tokio::test]
async fn add_attachment_rejects_a_bad_content_type_without_calling_jira() {
    let (server, client) = setup().await;
    let error = client
        .jira()
        .add_attachment("QA-7", "a.txt", b"x".to_vec(), "not a mime")
        .await
        .unwrap_err();
    assert!(matches!(error, Error::InvalidInput(_)));
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn add_remote_link_points_back_to_qa_hub() {
    let (server, client) = setup().await;
    let url = "https://qa-hub.example/w/1/executions/7";
    api("POST", "/rest/api/3/issue/QA-7/remotelink")
        .and(body_json(json!({
            "globalId": url,
            "application": { "type": "qa-hub", "name": "QA Hub" },
            "object": { "url": url, "title": "Execution #7 (TC-42)" }
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({
            "id": 10000, "self": "https://acme.atlassian.net/rest/api/3/issue/QA-7/remotelink/10000"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let link = client
        .jira()
        .add_remote_link("QA-7", url, "Execution #7 (TC-42)")
        .await
        .unwrap();
    assert_eq!(link.id, 10000);
}

#[tokio::test]
async fn add_comment_sends_adf() {
    let (server, client) = setup().await;
    api("POST", "/rest/api/3/issue/QA-7/comment")
        .and(body_json(json!({
            "body": {
                "type": "doc", "version": 1,
                "content": [{ "type": "paragraph", "content": [
                    { "type": "text", "text": "Retested: " },
                    { "type": "text", "text": "still failing", "marks": [{ "type": "strong" }] }
                ]}]
            }
        })))
        .respond_with(
            ResponseTemplate::new(201).set_body_json(json!({ "id": "10200", "body": {} })),
        )
        .expect(1)
        .mount(&server)
        .await;

    let comment = client
        .jira()
        .add_comment(
            "QA-7",
            &doc(vec![paragraph(vec![
                text("Retested: "),
                text("still failing").strong(),
            ])]),
        )
        .await
        .unwrap();
    assert_eq!(comment.id, "10200");
}

#[tokio::test]
async fn transitions_list_and_apply() {
    let (server, client) = setup().await;
    api("GET", "/rest/api/3/issue/QA-7/transitions")
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "transitions": [
                { "id": "21", "name": "Start", "to": { "name": "In Progress", "statusCategory": { "key": "indeterminate" } } },
                { "id": "31", "name": "Close", "to": { "name": "Done", "statusCategory": { "key": "done" } } }
            ]
        })))
        .expect(1)
        .mount(&server)
        .await;
    api("POST", "/rest/api/3/issue/QA-7/transitions")
        .and(body_json(json!({ "transition": { "id": "31" } })))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;

    let transitions = client.jira().transitions("QA-7").await.unwrap();
    assert_eq!(transitions.len(), 2);
    assert_eq!(transitions[1].to.category, StatusCategory::Done);
    client.jira().transition_issue("QA-7", "31").await.unwrap();
}

#[tokio::test]
async fn maps_jira_error_responses() {
    let (server, client) = setup().await;
    api("GET", "/rest/api/3/myself")
        .respond_with(ResponseTemplate::new(401).set_body_string("Client must be authenticated"))
        .mount(&server)
        .await;
    api("GET", "/rest/api/3/project/search")
        .respond_with(ResponseTemplate::new(403).set_body_json(json!({
            "errorMessages": ["You do not have permission to browse projects."], "errors": {}
        })))
        .mount(&server)
        .await;
    api("GET", "/rest/api/3/issue/QA-404")
        .respond_with(ResponseTemplate::new(404).set_body_json(json!({
            "errorMessages": ["Issue does not exist or you do not have permission to see it."], "errors": {}
        })))
        .mount(&server)
        .await;
    api("POST", "/rest/api/3/issue")
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "errorMessages": [],
            "errors": {
                "summary": "You must specify a summary of the issue.",
                "priority": "Specify the Priority (name) in the string format"
            }
        })))
        .mount(&server)
        .await;

    let jira = client.jira();
    assert!(matches!(
        jira.myself().await.unwrap_err(),
        Error::Unauthorized
    ));

    match jira.list_projects().await.unwrap_err() {
        Error::Forbidden { messages } => {
            assert_eq!(messages, ["You do not have permission to browse projects."]);
        }
        other => panic!("expected Forbidden, got {other:?}"),
    }

    let not_found = jira.get_issue("QA-404").await.unwrap_err();
    assert_eq!(not_found.status(), Some(404));
    assert!(
        not_found.to_string().contains("Issue does not exist"),
        "{not_found}"
    );

    let invalid = jira
        .create_issue(&CreateIssue {
            project_key: "QA".into(),
            issue_type: IdOrName::Name("Bug".into()),
            summary: "x".into(),
            description: doc(vec![]),
            labels: vec![],
            priority: Some(IdOrName::Name("Urgentíssimo".into())),
            extra_fields: Map::new(),
        })
        .await
        .unwrap_err();
    match invalid {
        Error::Validation {
            messages,
            field_errors,
        } => {
            assert!(messages.is_empty());
            assert_eq!(field_errors.len(), 2);
            assert_eq!(
                field_errors["priority"],
                "Specify the Priority (name) in the string format"
            );
        }
        other => panic!("expected Validation, got {other:?}"),
    }
}
