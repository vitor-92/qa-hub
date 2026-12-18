import { describe, expect, it } from "vitest";

import type { Activity } from "@/lib/api";

import { actionKey, activityValues } from "./activity";

const activity = (action: string, metadata: Record<string, unknown>): Activity => ({
  id: "1",
  action,
  entity_type: "x",
  entity_id: "2",
  metadata: metadata as Activity["metadata"],
  actor_name: "Theo Tester",
  created_at: "2026-12-18T10:00:00Z",
});

describe("actionKey", () => {
  it("turns known actions into message keys", () => {
    expect(actionKey("test_execution.result_recorded")).toBe("test_execution_result_recorded");
  });

  it("returns null for actions without a sentence", () => {
    expect(actionKey("member.removed")).toBeNull();
  });
});

describe("activityValues", () => {
  it("reads keys and statuses from the metadata", () => {
    const values = activityValues(
      activity("test_execution.result_recorded", { cycle: "CHK-C3", case: "CHK-T7", status: "failed" }),
    );
    expect(values).toMatchObject({ actor: "Theo Tester", cycle: "CHK-C3", case: "CHK-T7", status: "failed" });
  });

  it("ignores values of the wrong type", () => {
    const values = activityValues(activity("test_cycle.created", { key: { nested: true }, name: 42 }));
    expect(values.cycle).toBe("");
    expect(values.name).toBe("42");
  });
});
