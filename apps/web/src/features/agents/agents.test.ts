import { describe, expect, it } from "vitest";

import { ApiError, ApiUnreachableError, type AgentRunEvent } from "@/lib/api";
import { parseRunEvent, parseRunSummary } from "@/lib/api/run-events";

import { editsOf, toCard } from "./case-edits";
import type { GeneratedCase } from "./outputs";
import { formatElapsed } from "./run-progress";
import { describeRunError } from "./run-error";
import { isFinished, mergeEvents } from "./use-agent-run";

function event(seq: number): AgentRunEvent {
  return { seq, type: "progress", at: "2026-12-18T10:00:00Z", payload: {} } as AgentRunEvent;
}

describe("run events", () => {
  it("parses progress and done payloads and ignores anything else", () => {
    expect(parseRunEvent('{"seq":3,"type":"progress","at":"2026-12-18T10:00:00Z","payload":{"type":"status"}}')?.seq).toBe(3);
    expect(parseRunEvent('{"seq":"3"}')).toBeNull();
    expect(parseRunEvent("not json")).toBeNull();
    expect(parseRunSummary('{"id":"r1","status":"succeeded"}')?.status).toBe("succeeded");
    expect(parseRunSummary("[]")).toBeNull();
  });

  it("merges events once each, in order", () => {
    const merged = mergeEvents([event(1), event(3)], [event(2), event(3), event(4)]);
    expect(merged.map((item) => item.seq)).toEqual([1, 2, 3, 4]);
  });

  it("knows which statuses are final", () => {
    expect(["queued", "running"].map((status) => isFinished(status as "queued"))).toEqual([false, false]);
    expect(["succeeded", "failed", "cancelled"].every((status) => isFinished(status as "failed"))).toBe(true);
  });

  it("formats elapsed time", () => {
    expect(formatElapsed(4_200)).toBe("0:04");
    expect(formatElapsed(125_000)).toBe("2:05");
  });
});

describe("describeRunError", () => {
  it("has copy for the agents service being down and for the run limit", () => {
    expect(describeRunError(new ApiError(503, "agents_unavailable", "down"))).toEqual({
      kind: "translated",
      key: "agentsUnavailable",
    });
    expect(describeRunError(new ApiError(429, "too_many_runs", "limit"))).toEqual({ kind: "translated", key: "tooManyRuns" });
    expect(describeRunError(new ApiUnreachableError())).toEqual({ kind: "translated", key: "network" });
  });
});

const generated: GeneratedCase = {
  title: "Expired coupon is rejected",
  objective: "Coupons past their date cannot be used",
  technique: "boundary_values",
  priority: "high",
  preconditions: ["A coupon that expired yesterday"],
  steps: [{ action: "Apply the coupon", expected: "It is rejected" }],
  testData: [],
  automationLevel: "ui",
  tags: ["coupons"],
};

describe("editsOf", () => {
  it("sends nothing when the reviewer changed nothing", () => {
    expect(editsOf(toCard(generated, 0), generated)).toBeNull();
  });

  it("sends only the fields that changed", () => {
    const card = {
      ...toCard(generated, 0),
      title: "Expired coupon shows an error",
      technique: "error_guessing",
      steps: [...generated.steps, { action: "Reload", expected: "Total unchanged" }],
    };
    expect(editsOf(card, generated)).toEqual({
      title: "Expired coupon shows an error",
      labels: ["error-guessing", "coupons"],
      steps: [
        { action: "Apply the coupon", expected_result: "It is rejected", test_data: "" },
        { action: "Reload", expected_result: "Total unchanged", test_data: "" },
      ],
    });
  });

  it("writes edited preconditions as a list", () => {
    const card = { ...toCard(generated, 0), preconditions: "Signed in\n\n A coupon that expired yesterday " };
    expect(editsOf(card, generated)?.preconditions).toBe("- Signed in\n- A coupon that expired yesterday");
  });
});
