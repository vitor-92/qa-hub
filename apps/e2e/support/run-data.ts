import { readFileSync } from "node:fs";

import { RUN_FILE } from "./env";
import type { TestUser } from "./users";

/** What the setup project created for this run. */
export interface RunData {
  owner: TestUser;
  viewer: TestUser;
  /** Owned by `owner`; `viewer` is a viewer in it and has it active. */
  sharedWorkspace: { id: string; name: string };
  /** A project of the shared workspace with one test case, `sharedCase`. */
  sharedProject: { id: string; key: string };
  sharedCase: { key: string; title: string };
  /** A cycle of the shared project with `sharedCase` in it, not executed yet. */
  sharedCycle: { key: string; executionId: string };
}

export function readRunData(): RunData {
  return JSON.parse(readFileSync(RUN_FILE, "utf8")) as RunData;
}
