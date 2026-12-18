//! Follows a run on the agents service until it ends, storing every progress
//! event and the final result.
//!
//! The agents service keeps a run in memory and replays all of its events
//! from the start on every connection to its stream, so the follower can
//! reconnect at any time: event number `n` of the stream is `seq = n`, and
//! events already stored are skipped.

use std::time::Duration;

use serde_json::Value;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

use super::{
    RunContext,
    client::{AgentsError, RemoteRun},
    hub::HubMessage,
    sse::SseParser,
};
use crate::{
    db::{self, agent_runs::RunResult},
    domain::agent_run::AgentRunStatus,
};

/// Reconnections in a row before the run is given up as lost.
const MAX_ATTEMPTS: u32 = 8;
/// Longest text kept per string field of an event.
const EVENT_TEXT_MAX: usize = 4_000;

enum StreamEnd {
    /// The stream sent `done`.
    Done,
    /// The connection closed or failed before `done`.
    Broken,
}

/// Follows `run_id` in the background.
pub fn spawn(context: RunContext, run_id: Uuid, remote_id: String) {
    tokio::spawn(async move {
        if let Err(error) = follow(&context, run_id, &remote_id).await {
            tracing::error!(%run_id, error = ?error, "following an agent run failed");
            let _ = fail(
                &context,
                run_id,
                "internal_error",
                "QA Hub could not record the result of this run.",
            )
            .await;
        }
    });
}

fn backoff(attempt: u32) -> Duration {
    Duration::from_millis(250 * 2u64.pow(attempt.min(5)))
}

async fn follow(context: &RunContext, run_id: Uuid, remote_id: &str) -> anyhow::Result<()> {
    let mut attempts = 0;
    loop {
        match stream(context, run_id, remote_id).await? {
            StreamEnd::Done => break,
            StreamEnd::Broken => {
                match context.client.run(remote_id).await {
                    Ok(None) => {
                        fail(
                            context,
                            run_id,
                            "interrupted",
                            "The agents service no longer has this run; it was probably restarted.",
                        )
                        .await?;
                        return Ok(());
                    }
                    Ok(Some(run)) if is_final(&run.status) => break,
                    Ok(Some(_)) | Err(_) => {}
                }
                attempts += 1;
                if attempts > MAX_ATTEMPTS {
                    fail(
                        context,
                        run_id,
                        "agents_unreachable",
                        "QA Hub lost contact with the agents service while the run was in progress.",
                    )
                    .await?;
                    return Ok(());
                }
                tokio::time::sleep(backoff(attempts)).await;
            }
        }
    }
    finalize(context, run_id, remote_id).await
}

/// Reads the stream once, storing new events. Errors are database errors;
/// a failing connection is a [`StreamEnd::Broken`].
async fn stream(context: &RunContext, run_id: Uuid, remote_id: &str) -> anyhow::Result<StreamEnd> {
    let Ok(mut response) = context.client.events(remote_id).await else {
        return Ok(StreamEnd::Broken);
    };
    let mut stored = db::agent_runs::last_seq(&context.db, run_id).await?;
    let mut parser = SseParser::default();
    let mut seen = 0;
    loop {
        let chunk = match response.chunk().await {
            Ok(Some(chunk)) => chunk,
            Ok(None) | Err(_) => return Ok(StreamEnd::Broken),
        };
        for message in parser.push(&chunk) {
            match message.event.as_str() {
                "progress" => {
                    seen += 1;
                    if seen > stored {
                        let event: Value = serde_json::from_str(&message.data).unwrap_or_else(
                            |_| serde_json::json!({ "type": "status", "message": message.data }),
                        );
                        store_event(context, run_id, seen, event).await?;
                        stored = seen;
                    }
                }
                "done" => return Ok(StreamEnd::Done),
                _ => {}
            }
        }
    }
}

/// Cuts long strings so one chatty event cannot bloat the table.
fn trim_event(value: &mut Value) {
    match value {
        Value::String(text) if text.chars().count() > EVENT_TEXT_MAX => {
            let mut cut: String = text.chars().take(EVENT_TEXT_MAX).collect();
            cut.push('…');
            *text = cut;
        }
        Value::Object(map) => map.values_mut().for_each(trim_event),
        Value::Array(items) => items.iter_mut().for_each(trim_event),
        _ => {}
    }
}

async fn store_event(
    context: &RunContext,
    run_id: Uuid,
    seq: i32,
    mut event: Value,
) -> anyhow::Result<()> {
    let at = event
        .get("at")
        .and_then(Value::as_str)
        .and_then(|at| OffsetDateTime::parse(at, &Rfc3339).ok());
    if let Value::Object(map) = &mut event {
        map.remove("at");
    }
    trim_event(&mut event);
    let event_type = event
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("status")
        .chars()
        .take(40)
        .collect::<String>();

    db::agent_runs::insert_event(&context.db, run_id, seq, &event_type, &event, at).await?;
    context.hub.publish(
        run_id,
        HubMessage::Event(db::agent_runs::EventRow {
            seq,
            event_type,
            payload: event,
            at: at.unwrap_or_else(OffsetDateTime::now_utc),
        }),
    );
    Ok(())
}

fn is_final(status: &str) -> bool {
    AgentRunStatus::parse(status).is_some_and(AgentRunStatus::is_finished)
}

/// Reads the final record and stores the result.
async fn finalize(context: &RunContext, run_id: Uuid, remote_id: &str) -> anyhow::Result<()> {
    let mut attempts = 0;
    let run: RemoteRun = loop {
        match context.client.run(remote_id).await {
            Ok(Some(run)) if is_final(&run.status) => break run,
            Ok(None) => {
                fail(
                    context,
                    run_id,
                    "interrupted",
                    "The agents service no longer has this run; it was probably restarted.",
                )
                .await?;
                return Ok(());
            }
            Ok(Some(_)) | Err(AgentsError::Unreachable(_) | AgentsError::Unexpected(_)) => {}
            Err(error @ AgentsError::Rejected { .. }) => {
                tracing::warn!(%run_id, %error, "reading a finished run was refused");
            }
        }
        attempts += 1;
        if attempts > MAX_ATTEMPTS {
            fail(
                context,
                run_id,
                "agents_unreachable",
                "QA Hub could not read the result from the agents service.",
            )
            .await?;
            return Ok(());
        }
        tokio::time::sleep(backoff(attempts)).await;
    };

    // Events the stream did not deliver (when it broke just before the end).
    let stored = db::agent_runs::last_seq(&context.db, run_id).await?;
    for (index, event) in run.events.iter().enumerate() {
        let seq = i32::try_from(index + 1).unwrap_or(i32::MAX);
        if seq > stored {
            store_event(context, run_id, seq, event.clone()).await?;
        }
    }

    let status = AgentRunStatus::parse(&run.status).unwrap_or(AgentRunStatus::Failed);
    let mut result = RunResult::default();
    if let Some(outcome) = run.outcome {
        result.output = Some(outcome.output);
        result.static_analysis = outcome.static_analysis;
        result.model = outcome.model;
        result.turns = outcome.turns;
        result.duration_ms = outcome.duration_ms;
        if let Some(usage) = outcome.usage {
            result.input_tokens = usage.input_tokens;
            result.output_tokens = usage.output_tokens;
            result.cost_usd = usage.cost_usd;
        }
    }
    if let Some(error) = run.error {
        result.error_code = Some(error.code);
        result.error_message = Some(error.message);
    }
    if status == AgentRunStatus::Failed && result.error_message.is_none() {
        result.error_code = Some("failed".to_owned());
        result.error_message = Some("The run failed without a reason.".to_owned());
    }
    if status == AgentRunStatus::Succeeded && result.output.is_none() {
        return fail(
            context,
            run_id,
            "invalid_output",
            "The agents service reported success without a result.",
        )
        .await;
    }

    db::agent_runs::finish(&context.db, run_id, status, result).await?;
    context.hub.finish(run_id);
    Ok(())
}

/// Ends an active run as failed. A run that already ended is left as it is.
pub async fn fail(
    context: &RunContext,
    run_id: Uuid,
    code: &str,
    message: &str,
) -> anyhow::Result<()> {
    db::agent_runs::finish(
        &context.db,
        run_id,
        AgentRunStatus::Failed,
        RunResult {
            error_code: Some(code.to_owned()),
            error_message: Some(message.to_owned()),
            ..RunResult::default()
        },
    )
    .await?;
    context.hub.finish(run_id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn long_strings_are_cut() {
        let mut event = json!({ "type": "text", "text": "x".repeat(5_000), "n": 1 });
        trim_event(&mut event);
        assert_eq!(
            event["text"].as_str().map(|text| text.chars().count()),
            Some(EVENT_TEXT_MAX + 1)
        );
        assert_eq!(event["n"], 1);
    }

    #[test]
    fn backoff_grows_and_stops_growing() {
        assert!(backoff(1) < backoff(2));
        assert_eq!(backoff(5), backoff(9));
    }
}
