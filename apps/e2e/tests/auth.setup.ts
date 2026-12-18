import { mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";

import { test as setup } from "@playwright/test";

import { QaHubApi } from "../support/api";
import { BASE_URL, RUN_FILE, STORAGE_STATE } from "../support/env";
import type { RunData } from "../support/run-data";
import { uniqueId } from "../support/users";

/**
 * Creates this run's accounts through the API and saves their signed-in
 * browser state, so the specs start authenticated without going through the
 * sign-in form. New accounts every run: the suite never depends on the seed
 * or on what an earlier run left behind.
 */
setup("create the owner and viewer accounts", async ({ playwright }) => {
  mkdirSync(path.dirname(RUN_FILE), { recursive: true });

  const ownerRequest = await playwright.request.newContext({ baseURL: BASE_URL });
  const viewerRequest = await playwright.request.newContext({ baseURL: BASE_URL });
  const ownerApi = new QaHubApi(ownerRequest);
  const viewerApi = new QaHubApi(viewerRequest);

  const owner = await ownerApi.register("Owner");
  const viewer = await viewerApi.register("Viewer");

  const shared = await ownerApi.createWorkspace(`E2E Shared ${uniqueId()}`);
  await ownerApi.addMember(shared.id, viewer.email, "viewer");
  const sharedProject = await ownerApi.createProject(shared.id, "SHR", "Shared library");
  const sharedCase = await ownerApi.createCase(shared.id, sharedProject.id, {
    title: "Viewer can read a case",
    priority: "high",
    steps: [{ action: "Open the case", expected_result: "Every field is read-only" }],
  });
  const sharedCycle = await ownerApi.createCycle(shared.id, sharedProject.id, "Viewer can follow a cycle");
  await ownerApi.addToCycle(shared.id, sharedProject.id, sharedCycle.key, [sharedCase.id]);
  const [sharedExecution] = await ownerApi.executions(shared.id, sharedProject.id, sharedCycle.key);
  if (!sharedExecution) {
    throw new Error("The shared cycle has no execution.");
  }

  await ownerRequest.storageState({ path: STORAGE_STATE.owner });

  // The viewer starts in the shared workspace rather than their personal one.
  const viewerState = await viewerRequest.storageState();
  viewerState.cookies.push({
    name: "qa_workspace",
    value: shared.id,
    domain: new URL(BASE_URL).hostname,
    path: "/",
    expires: -1,
    httpOnly: true,
    secure: false,
    sameSite: "Lax",
  });
  writeFileSync(STORAGE_STATE.viewer, JSON.stringify(viewerState, null, 2));

  const run: RunData = {
    owner,
    viewer,
    sharedWorkspace: { id: shared.id, name: shared.name },
    sharedProject: { id: sharedProject.id, key: sharedProject.key },
    sharedCase: { key: sharedCase.key, title: sharedCase.title },
    sharedCycle: { key: sharedCycle.key, executionId: sharedExecution.id },
  };
  writeFileSync(RUN_FILE, JSON.stringify(run, null, 2));

  await Promise.all([ownerRequest.dispose(), viewerRequest.dispose()]);
});
