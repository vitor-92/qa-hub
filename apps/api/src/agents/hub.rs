//! Fan-out of live run events to the browsers watching them.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use tokio::sync::broadcast;
use uuid::Uuid;

use crate::db::agent_runs::EventRow;

/// Events buffered per run for slow subscribers. A subscriber that falls
/// further behind reads the missed events from the database.
const CAPACITY: usize = 256;

#[derive(Debug, Clone)]
pub enum HubMessage {
    /// A progress event, already stored.
    Event(EventRow),
    /// The run reached a final state, already stored.
    Finished,
}

/// One `broadcast` channel per run that is being followed or watched. The
/// database is the source of truth; the hub only spares watchers from
/// polling it.
#[derive(Debug, Clone, Default)]
pub struct RunHub {
    channels: Arc<Mutex<HashMap<Uuid, broadcast::Sender<HubMessage>>>>,
}

impl RunHub {
    fn with_channels<T>(
        &self,
        f: impl FnOnce(&mut HashMap<Uuid, broadcast::Sender<HubMessage>>) -> T,
    ) -> T {
        let mut channels = self.channels.lock().unwrap_or_else(PoisonError::into_inner);
        f(&mut channels)
    }

    /// Starts listening to a run. Subscribe before reading stored events, so
    /// nothing published in between is missed.
    #[must_use]
    pub fn subscribe(&self, run_id: Uuid) -> broadcast::Receiver<HubMessage> {
        self.with_channels(|channels| {
            channels
                .entry(run_id)
                .or_insert_with(|| broadcast::channel(CAPACITY).0)
                .subscribe()
        })
    }

    pub fn publish(&self, run_id: Uuid, message: HubMessage) {
        self.with_channels(|channels| {
            if let Some(sender) = channels.get(&run_id) {
                // No receiver is fine: nobody is watching.
                let _ = sender.send(message);
            }
        });
    }

    /// Tells watchers the run ended and drops its channel.
    pub fn finish(&self, run_id: Uuid) {
        self.with_channels(|channels| {
            if let Some(sender) = channels.remove(&run_id) {
                let _ = sender.send(HubMessage::Finished);
            }
        });
    }

    /// Drops the channel of a run nobody watches any more.
    pub fn release(&self, run_id: Uuid) {
        self.with_channels(|channels| {
            if channels
                .get(&run_id)
                .is_some_and(|sender| sender.receiver_count() == 0)
            {
                channels.remove(&run_id);
            }
        });
    }

    /// Runs with a channel, for tests.
    #[must_use]
    pub fn len(&self) -> usize {
        self.with_channels(|channels| channels.len())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use serde_json::json;
    use time::OffsetDateTime;

    use super::*;

    fn event(seq: i32) -> EventRow {
        EventRow {
            seq,
            event_type: "status".into(),
            payload: json!({ "type": "status", "message": "x" }),
            at: OffsetDateTime::now_utc(),
        }
    }

    #[tokio::test]
    async fn subscribers_get_events_then_the_end() {
        let hub = RunHub::default();
        let run = Uuid::now_v7();
        let mut receiver = hub.subscribe(run);

        hub.publish(run, HubMessage::Event(event(1)));
        hub.finish(run);

        assert!(matches!(receiver.recv().await.unwrap(), HubMessage::Event(e) if e.seq == 1));
        assert!(matches!(
            receiver.recv().await.unwrap(),
            HubMessage::Finished
        ));
        assert!(hub.is_empty());
    }

    #[test]
    fn channels_without_watchers_are_released() {
        let hub = RunHub::default();
        let run = Uuid::now_v7();
        let receiver = hub.subscribe(run);
        hub.release(run);
        assert_eq!(hub.len(), 1);
        drop(receiver);
        hub.release(run);
        assert!(hub.is_empty());
        // Publishing to a run nobody watches is a no-op.
        hub.publish(run, HubMessage::Finished);
    }
}
