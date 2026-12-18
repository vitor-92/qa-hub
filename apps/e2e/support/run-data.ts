import { readFileSync } from "node:fs";

import { RUN_FILE } from "./env";
import type { TestUser } from "./users";

/** What the setup project created for this run. */
export interface RunData {
  owner: TestUser;
  viewer: TestUser;
  /** Owned by `owner`; `viewer` is a viewer in it and has it active. */
  sharedWorkspace: { id: string; name: string };
}

export function readRunData(): RunData {
  return JSON.parse(readFileSync(RUN_FILE, "utf8")) as RunData;
}
