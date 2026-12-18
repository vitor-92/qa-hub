import { agentRunsApi } from "./browser";
import type { AgentRunEvent, AgentRunSummary } from "./types";

export interface RunEventHandlers {
  /** A progress event, in order. After a reconnect, only events not seen yet arrive. */
  onEvent: (event: AgentRunEvent) => void;
  /** The run ended. The stream is closed. */
  onDone: (run: AgentRunSummary) => void;
  /**
   * The stream broke. `retrying` is true while the browser reconnects on its
   * own (sending `Last-Event-ID`), false when it gave up.
   */
  onError?: (retrying: boolean) => void;
}

function parse(data: string): unknown {
  try {
    return JSON.parse(data) as unknown;
  } catch {
    return undefined;
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

/** A progress event from the stream, or `null` when it is not one. */
export function parseRunEvent(data: string): AgentRunEvent | null {
  const value = parse(data);
  if (
    isRecord(value) &&
    typeof value.seq === "number" &&
    typeof value.type === "string" &&
    isRecord(value.payload) &&
    typeof value.at === "string"
  ) {
    return value as unknown as AgentRunEvent;
  }
  return null;
}

/** The run summary sent with `done`, or `null`. */
export function parseRunSummary(data: string): AgentRunSummary | null {
  const value = parse(data);
  return isRecord(value) && typeof value.id === "string" && typeof value.status === "string"
    ? (value as unknown as AgentRunSummary)
    : null;
}

/**
 * Follows a run's progress over server-sent events from the API (same
 * origin, so the session cookie goes along). Returns a function that stops
 * following.
 */
export function followRunEvents(workspaceId: string, runId: string, handlers: RunEventHandlers): () => void {
  const source = new EventSource(agentRunsApi(workspaceId).eventsUrl(runId));

  source.addEventListener("progress", (message) => {
    const event = parseRunEvent((message as MessageEvent<string>).data);
    if (event) {
      handlers.onEvent(event);
    }
  });
  source.addEventListener("done", (message) => {
    // Closing here stops the browser from reconnecting to a finished run.
    source.close();
    const run = parseRunSummary((message as MessageEvent<string>).data);
    if (run) {
      handlers.onDone(run);
    }
  });
  source.onerror = () => {
    handlers.onError?.(source.readyState !== EventSource.CLOSED);
  };

  return () => source.close();
}
