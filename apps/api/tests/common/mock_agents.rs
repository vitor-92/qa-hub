//! A stand-in for the agents service (`apps/agents`), speaking the same
//! protocol: `POST /v1/runs`, `GET /v1/runs/:id`, `POST /v1/runs/:id/cancel`
//! and the `GET /v1/runs/:id/events` stream (every past event as `progress`,
//! then live ones, then `done`).
//!
//! What a run does depends on its input text:
//! - `HOLD`: one event, then keeps running until cancelled;
//! - `SLOW`: three events 40 ms apart, then succeeds;
//! - `FAIL`: one event, then fails with `max_turns`;
//! - `REJECT`: refused with `422` before it starts;
//! - anything else: two events, then succeeds.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use std::{
    collections::HashMap,
    convert::Infallible,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Json, Router,
    body::Body,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use qa_hub_api::config::AgentsConfig;
use serde_json::{Value, json};
use tokio::sync::{mpsc, watch};

pub const TOKEN: &str = "mock-agents-token-0123456789";

#[derive(Clone)]
struct MockRun {
    task: String,
    provider: String,
    status: String,
    events: Vec<Value>,
    outcome: Option<Value>,
    error: Option<Value>,
}

#[derive(Clone, Default)]
struct Shared {
    runs: Arc<Mutex<HashMap<String, MockRun>>>,
    changes: Arc<Mutex<HashMap<String, watch::Sender<u64>>>>,
    /// Every accepted `POST /v1/runs` body.
    starts: Arc<Mutex<Vec<Value>>>,
}

impl Shared {
    fn update(&self, id: &str, change: impl FnOnce(&mut MockRun)) {
        if let Some(run) = self.runs.lock().unwrap().get_mut(id) {
            change(run);
        }
        if let Some(sender) = self.changes.lock().unwrap().get(id) {
            sender.send_modify(|version| *version += 1);
        }
    }

    fn event(&self, id: &str, message: &str) {
        let event =
            json!({ "type": "status", "message": message, "at": "2026-12-18T10:00:00.000Z" });
        self.update(id, |run| run.events.push(event));
    }
}

/// A running mock agents service.
pub struct MockAgents {
    pub addr: SocketAddr,
    shared: Shared,
}

impl MockAgents {
    pub async fn start() -> Self {
        let shared = Shared::default();
        let router = Router::new()
            .route("/v1/providers", get(providers))
            .route("/v1/runs", post(start_run))
            .route("/v1/runs/{id}", get(get_run))
            .route("/v1/runs/{id}/cancel", post(cancel_run))
            .route("/v1/runs/{id}/events", get(events))
            .with_state(shared.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        Self { addr, shared }
    }

    /// API configuration pointing at this mock.
    pub fn config(&self, max_active_runs: i64) -> AgentsConfig {
        AgentsConfig {
            url: format!("http://{}", self.addr),
            token: Some(TOKEN.to_owned()),
            max_active_runs,
        }
    }

    /// How many runs the API started here.
    pub fn starts(&self) -> Vec<Value> {
        self.shared.starts.lock().unwrap().clone()
    }

    /// A run that already succeeded, as if started before the API restarted.
    pub fn seed_succeeded_run(&self, id: &str, output: Value) {
        self.shared.runs.lock().unwrap().insert(
            id.to_owned(),
            MockRun {
                task: "generate-test-cases".into(),
                provider: "replay".into(),
                status: "succeeded".into(),
                events: vec![
                    json!({ "type": "status", "message": "Preparing" }),
                    json!({ "type": "text", "text": "Thinking" }),
                ],
                outcome: Some(json!({ "output": output, "model": "replay", "usage": { "inputTokens": 0, "outputTokens": 0, "costUsd": 0 } })),
                error: None,
            },
        );
    }
}

fn authorized(headers: &HeaderMap) -> bool {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        == Some(&format!("Bearer {TOKEN}"))
}

fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "error": { "code": "unauthorized", "message": "bad token" } })),
    )
        .into_response()
}

async fn providers(headers: HeaderMap) -> Response {
    if !authorized(&headers) {
        return unauthorized();
    }
    Json(json!([{
        "id": "replay",
        "label": "Replay (recorded runs, no model)",
        "capabilities": { "repositoryAccess": true, "subagents": true, "nativeSkills": true },
        "status": { "available": true, "detail": "recorded runs for generate-test-cases" }
    }]))
    .into_response()
}

/// A `TestCaseSet` with three cases.
pub fn test_case_set() -> Value {
    let case = |title: &str, priority: &str| {
        json!({
            "title": title,
            "objective": "Protects the daily transfer limit",
            "technique": "boundary_values",
            "priority": priority,
            "preconditions": ["Account A has 10,000.00"],
            "steps": [
                { "action": "Transfer the amount", "expected": "The transfer is rejected" },
                { "action": "Open the statement", "expected": "No debit is listed" }
            ],
            "testData": [{ "name": "amount", "value": "5000.01", "reason": "one cent above" }],
            "automation": { "level": "api", "rationale": "pure rule" },
            "tags": ["transfers"]
        })
    };
    json!({
        "summary": "Daily limit rules",
        "testCases": [
            case("Transfer one cent above the limit is rejected", "critical"),
            case("Transfer exactly at the limit is accepted", "high"),
            case("Second transfer that crosses the limit is rejected", "medium"),
        ],
        "openQuestions": [{ "question": "Which time zone ends the day?", "whyItMatters": "Limits reset at midnight" }],
        "coverageNotes": []
    })
}

fn audit_output() -> Value {
    json!({
        "verdict": "Not reliable yet.",
        "stack": { "languages": ["JavaScript"], "testFrameworks": ["node:test"], "testCommands": ["npm test"] },
        "inventory": [{ "level": "unit", "testFiles": 2, "testCases": 6 }],
        "untestedModules": [],
        "findings": [],
        "strengths": [],
        "reliabilityScore": 42,
        "limitations": []
    })
}

async fn start_run(
    State(shared): State<Shared>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorized(&headers) {
        return unauthorized();
    }
    let text = body["input"].to_string();
    if text.contains("REJECT") {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": { "code": "validation_failed", "message": "requirement: rejected by the mock" } })),
        )
            .into_response();
    }
    shared.starts.lock().unwrap().push(body.clone());

    let id = uuid::Uuid::now_v7().to_string();
    let task = body["taskId"].as_str().unwrap().to_owned();
    let provider = body["provider"].as_str().unwrap().to_owned();
    shared.runs.lock().unwrap().insert(
        id.clone(),
        MockRun {
            task: task.clone(),
            provider: provider.clone(),
            status: "running".into(),
            events: Vec::new(),
            outcome: None,
            error: None,
        },
    );
    shared
        .changes
        .lock()
        .unwrap()
        .insert(id.clone(), watch::channel(0).0);

    let script = shared.clone();
    let run_id = id.clone();
    tokio::spawn(async move {
        let succeed = |shared: &Shared| {
            let output = if task == "audit-repository" {
                audit_output()
            } else {
                test_case_set()
            };
            let static_analysis = (task == "audit-repository")
                .then(|| json!({ "status": "ok", "facts": { "summary": { "testFiles": 2, "testCases": 6 } } }));
            shared.update(&run_id, |run| {
                run.status = "succeeded".into();
                run.outcome = Some(json!({
                    "runId": run_id, "taskId": task, "provider": "replay", "output": output,
                    "usage": { "inputTokens": 120, "outputTokens": 340, "costUsd": 0.01 },
                    "model": "mock-model", "turns": 3, "durationMs": 25,
                    "staticAnalysis": static_analysis,
                }));
            });
        };
        if text.contains("HOLD") {
            script.event(&run_id, "Holding until cancelled");
        } else if text.contains("SLOW") {
            for n in 1..=3 {
                tokio::time::sleep(Duration::from_millis(40)).await;
                script.event(&run_id, &format!("Step {n}"));
            }
            succeed(&script);
        } else if text.contains("FAIL") {
            script.event(&run_id, "Trying");
            script.update(&run_id, |run| {
                run.status = "failed".into();
                run.error =
                    Some(json!({ "code": "max_turns", "message": "the model used all 30 turns" }));
            });
        } else {
            script.event(&run_id, "Preparing");
            script.event(&run_id, "Writing test cases");
            succeed(&script);
        }
    });

    (
        StatusCode::ACCEPTED,
        Json(json!({ "id": id, "taskId": body["taskId"], "provider": "replay", "status": "running" })),
    )
        .into_response()
}

async fn get_run(
    State(shared): State<Shared>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if !authorized(&headers) {
        return unauthorized();
    }
    let Some(run) = shared.runs.lock().unwrap().get(&id).cloned() else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": { "code": "not_found", "message": "run not found" } })),
        )
            .into_response();
    };
    let mut body = json!({ "id": id, "taskId": run.task, "provider": run.provider, "status": run.status, "events": run.events });
    if let Some(outcome) = run.outcome {
        body["outcome"] = outcome;
    }
    if let Some(error) = run.error {
        body["error"] = error;
    }
    Json(body).into_response()
}

async fn cancel_run(
    State(shared): State<Shared>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if !authorized(&headers) {
        return unauthorized();
    }
    let running = shared
        .runs
        .lock()
        .unwrap()
        .get(&id)
        .is_some_and(|run| run.status == "running");
    if !running {
        return (
            StatusCode::CONFLICT,
            Json(json!({ "error": { "code": "conflict", "message": "run is not running" } })),
        )
            .into_response();
    }
    shared.update(&id, |run| {
        run.status = "cancelled".into();
        run.error =
            Some(json!({ "code": "internal_error", "message": "This operation was aborted" }));
    });
    StatusCode::ACCEPTED.into_response()
}

fn finished(status: &str) -> bool {
    matches!(status, "succeeded" | "failed" | "cancelled")
}

async fn events(
    State(shared): State<Shared>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if !authorized(&headers) {
        return unauthorized();
    }
    let Some(mut changes) = shared
        .changes
        .lock()
        .unwrap()
        .get(&id)
        .map(watch::Sender::subscribe)
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let (sender, receiver) = mpsc::channel::<String>(16);
    tokio::spawn(async move {
        let mut sent = 0;
        loop {
            let run = shared.runs.lock().unwrap().get(&id).cloned().unwrap();
            for event in &run.events[sent..] {
                if sender
                    .send(format!("event: progress\ndata: {event}\n\n"))
                    .await
                    .is_err()
                {
                    return;
                }
            }
            sent = run.events.len();
            if finished(&run.status) {
                let done = json!({ "id": id, "status": run.status });
                let _ = sender.send(format!("event: done\ndata: {done}\n\n")).await;
                return;
            }
            if changes.changed().await.is_err() {
                return;
            }
        }
    });
    let stream = futures_util::stream::unfold(receiver, |mut receiver| async move {
        receiver
            .recv()
            .await
            .map(|frame| (Ok::<_, Infallible>(frame), receiver))
    });
    Response::builder()
        .header(header::CONTENT_TYPE, "text/event-stream")
        .body(Body::from_stream(stream))
        .unwrap()
}
