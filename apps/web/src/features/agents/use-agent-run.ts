"use client";

import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import {
  agentRunsApi,
  followRunEvents,
  type AgentRun,
  type AgentRunEvent,
  type AgentRunStatus,
  type StartAgentRunRequest,
} from "@/lib/api";

export function isFinished(status: AgentRunStatus): boolean {
  return status === "succeeded" || status === "failed" || status === "cancelled";
}

/** Appends events not seen yet, keeping them ordered by `seq`. */
export function mergeEvents(current: readonly AgentRunEvent[], incoming: readonly AgentRunEvent[]): AgentRunEvent[] {
  const seen = new Set(current.map((event) => event.seq));
  const added = incoming.filter((event) => !seen.has(event.seq));
  return added.length === 0 ? [...current] : [...current, ...added].sort((a, b) => a.seq - b.seq);
}

const POLL_MS = 2_000;

/**
 * One agent run followed live: start it, receive its progress over SSE, and
 * load its result when it ends. When the stream cannot be kept open, the
 * run is polled instead.
 */
export function useAgentRun(workspaceId: string, initialRun: AgentRun | null = null) {
  const api = useMemo(() => agentRunsApi(workspaceId), [workspaceId]);
  const [run, setRun] = useState<AgentRun | null>(initialRun);
  const [events, setEvents] = useState<AgentRunEvent[]>([]);
  const [reconnecting, setReconnecting] = useState(false);
  const [cancelling, setCancelling] = useState(false);
  const runId = run?.id ?? null;
  const active = run !== null && !isFinished(run.status);
  const activeRef = useRef(active);
  useEffect(() => {
    activeRef.current = active;
  }, [active]);

  // Follow the run's events: the stored ones first, then live ones. A
  // finished run's events are replayed too, for the log.
  useEffect(() => {
    if (runId === null) {
      return;
    }
    let poll: ReturnType<typeof setInterval> | undefined;
    const refresh = () =>
      api
        .get(runId)
        .then((latest) => {
          setRun(latest);
          if (isFinished(latest.status) && poll !== undefined) {
            clearInterval(poll);
          }
        })
        .catch(() => {});
    const stop = followRunEvents(workspaceId, runId, {
      onEvent: (event) => {
        setReconnecting(false);
        setEvents((current) => mergeEvents(current, [event]));
      },
      onDone: () => {
        setReconnecting(false);
        void refresh();
      },
      onError: (retrying) => {
        if (!activeRef.current) {
          return;
        }
        setReconnecting(true);
        if (!retrying && poll === undefined) {
          poll = setInterval(() => void refresh(), POLL_MS);
        }
      },
    });
    return () => {
      stop();
      if (poll !== undefined) {
        clearInterval(poll);
      }
    };
  }, [api, runId, workspaceId]);

  const start = useCallback(
    async (input: StartAgentRunRequest) => {
      const started = await api.start(input);
      setEvents([]);
      setRun(started);
      return started;
    },
    [api],
  );

  const cancel = useCallback(async () => {
    if (runId === null) {
      return;
    }
    setCancelling(true);
    try {
      setRun(await api.cancel(runId));
    } finally {
      setCancelling(false);
    }
  }, [api, runId]);

  /** Shows another run, e.g. one picked from the recent runs. */
  const open = useCallback((next: AgentRun) => {
    setEvents([]);
    setReconnecting(false);
    setRun(next);
  }, []);

  const reset = useCallback(() => {
    setRun(null);
    setEvents([]);
  }, []);

  return { run, events, active, reconnecting, cancelling, start, cancel, open, reset, setRun };
}
