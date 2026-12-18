use std::{convert::Infallible, time::Duration};

use axum::{
    extract::{Path, State},
    http::{HeaderMap, HeaderName, HeaderValue, header},
    response::{
        IntoResponse,
        sse::{Event, KeepAlive, Sse},
    },
};
use futures_util::stream;
use tokio::sync::{broadcast::error::RecvError, mpsc};
use uuid::Uuid;

use super::{AgentRunEvent, AgentRunSummary};
use crate::{
    agents::HubMessage,
    auth::CurrentUser,
    db,
    domain::Permission,
    error::{ApiError, ApiResult, ErrorBody},
    http::tags,
    state::AppState,
};

/// Comment lines sent while nothing happens, so proxies keep the connection.
const KEEP_ALIVE: Duration = Duration::from_secs(15);

fn progress(event: db::agent_runs::EventRow) -> Event {
    let seq = event.seq;
    Event::default()
        .event("progress")
        .id(seq.to_string())
        .json_data(AgentRunEvent::from(event))
        .unwrap_or_else(|_| Event::default().comment("unserializable event"))
}

/// The `Last-Event-ID` a reconnecting `EventSource` sends: events up to it
/// are not sent again.
fn last_event_id(headers: &HeaderMap) -> i32 {
    headers
        .get("last-event-id")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<i32>().ok())
        .filter(|seq| *seq >= 0)
        .unwrap_or(0)
}

/// Live progress of a run as server-sent events.
///
/// Sends every stored event after `Last-Event-ID` as `progress` events (the
/// SSE `id` is the event's `seq`), then live ones as they arrive, then one
/// `done` event whose data is the run summary, and closes. A comment is sent
/// every 15 seconds while nothing happens. Close the `EventSource` on `done`,
/// or it reconnects and receives `done` again.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/agent-runs/{run_id}/events",
    operation_id = "stream_agent_run_events",
    tag = tags::AGENTS,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("run_id" = Uuid, Path, description = "Agent run id"),
        ("Last-Event-ID" = Option<i32>, Header, description = "Resume after this event"),
    ),
    responses(
        (status = 200, description = "`text/event-stream`: `progress` events carrying an `AgentRunEvent`, then `done` carrying an `AgentRunSummary`", content_type = "text/event-stream", body = AgentRunEvent),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace or run not found", body = ErrorBody),
    )
)]
pub async fn events(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, run_id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> ApiResult<impl IntoResponse> {
    user.authorize(&state, workspace_id, Permission::Read)
        .await?;
    if db::agent_runs::find(&state.db, workspace_id, run_id)
        .await?
        .is_none()
    {
        return Err(ApiError::NotFound("agent run"));
    }

    let (sender, receiver) = mpsc::channel::<Event>(64);
    tokio::spawn(relay(
        state,
        workspace_id,
        run_id,
        last_event_id(&headers),
        sender,
    ));

    let events = stream::unfold(receiver, |mut receiver| async move {
        receiver
            .recv()
            .await
            .map(|event| (Ok::<_, Infallible>(event), receiver))
    });
    Ok((
        [
            // `no-transform` keeps proxies, including the web app's rewrite,
            // from compressing and therefore buffering the stream.
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("no-cache, no-transform"),
            ),
            (
                HeaderName::from_static("x-accel-buffering"),
                HeaderValue::from_static("no"),
            ),
        ],
        Sse::new(events).keep_alive(KeepAlive::new().interval(KEEP_ALIVE)),
    ))
}

/// Feeds one browser: stored events, then live ones, then `done`. Ends when
/// the run ends or the browser goes away.
async fn relay(
    state: AppState,
    workspace_id: Uuid,
    run_id: Uuid,
    mut last: i32,
    sender: mpsc::Sender<Event>,
) {
    let hub = state.agents.hub.clone();
    // Subscribe before reading the database, so nothing falls in between.
    let mut live = hub.subscribe(run_id);

    let outcome: anyhow::Result<()> = async {
        loop {
            for event in db::agent_runs::events_after(&state.db, run_id, last).await? {
                last = event.seq;
                if sender.send(progress(event)).await.is_err() {
                    return Ok(());
                }
            }
            let finished = db::agent_runs::status(&state.db, run_id)
                .await?
                .is_none_or(|status| status.is_finished());
            if finished {
                break;
            }
            // Wait for the next live event; anything missed (a lagging
            // receiver) is read from the database on the next turn.
            tokio::select! {
                () = sender.closed() => return Ok(()),
                message = live.recv() => match message {
                    Ok(HubMessage::Event(event)) if event.seq == last + 1 => {
                        last = event.seq;
                        if sender.send(progress(event)).await.is_err() {
                            return Ok(());
                        }
                    }
                    Ok(HubMessage::Event(_) | HubMessage::Finished) | Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => live = hub.subscribe(run_id),
                },
            }
        }
        if let Some(run) = db::agent_runs::find(&state.db, workspace_id, run_id).await? {
            let summary = AgentRunSummary::from(run);
            if let Ok(done) = Event::default().event("done").json_data(summary) {
                let _ = sender.send(done).await;
            }
        }
        Ok(())
    }
    .await;
    if let Err(error) = outcome {
        tracing::error!(%run_id, error = ?error, "streaming agent run events failed");
    }
    drop(live);
    hub.release(run_id);
}
