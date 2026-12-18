import type { AgentEvent } from "../providers/types.ts";
import type { RunOutcome } from "../runner.ts";

export type RunStatus = "queued" | "running" | "succeeded" | "failed" | "cancelled";

export interface RunRecord {
  id: string;
  taskId: string;
  provider: string;
  status: RunStatus;
  createdAt: string;
  finishedAt?: string;
  events: (AgentEvent & { at: string })[];
  outcome?: RunOutcome<unknown>;
  error?: { code: string; message: string };
}

type Listener = (record: RunRecord, event?: AgentEvent & { at: string }) => void;

/**
 * Keeps runs in memory and lets clients follow them live. Runs are owned by
 * the Rust API, which persists the outcome; this store only has to survive
 * as long as a run is being watched, so old runs are evicted.
 */
export class RunStore {
  private readonly runs = new Map<string, RunRecord>();
  private readonly listeners = new Map<string, Set<Listener>>();
  readonly controllers = new Map<string, AbortController>();

  constructor(private readonly capacity = 200) {}

  create(record: Omit<RunRecord, "events" | "status" | "createdAt">): RunRecord {
    const run: RunRecord = { ...record, status: "queued", createdAt: new Date().toISOString(), events: [] };
    this.runs.set(run.id, run);
    this.evict();
    return run;
  }

  get(id: string): RunRecord | undefined {
    return this.runs.get(id);
  }

  addEvent(id: string, event: AgentEvent): void {
    const run = this.runs.get(id);
    if (run === undefined) {
      return;
    }
    const stamped = { ...event, at: new Date().toISOString() };
    run.events.push(stamped);
    this.notify(run, stamped);
  }

  update(id: string, patch: Partial<RunRecord>): void {
    const run = this.runs.get(id);
    if (run === undefined) {
      return;
    }
    Object.assign(run, patch);
    this.notify(run);
  }

  subscribe(id: string, listener: Listener): () => void {
    const set = this.listeners.get(id) ?? new Set<Listener>();
    set.add(listener);
    this.listeners.set(id, set);
    return () => set.delete(listener);
  }

  private notify(run: RunRecord, event?: AgentEvent & { at: string }): void {
    for (const listener of this.listeners.get(run.id) ?? []) {
      listener(run, event);
    }
  }

  private evict(): void {
    for (const [id, run] of this.runs) {
      if (this.runs.size <= this.capacity) {
        break;
      }
      if (run.status !== "running" && run.status !== "queued") {
        this.runs.delete(id);
        this.listeners.delete(id);
      }
    }
  }
}

export function isFinished(status: RunStatus): boolean {
  return status === "succeeded" || status === "failed" || status === "cancelled";
}
