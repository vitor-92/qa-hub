import { defineConfig, devices } from "@playwright/test";

import { BASE_URL, STORAGE_STATE } from "./support/env";
import { webServers } from "./web-servers";

const CI = Boolean(process.env.CI);

/**
 * Browser channel, e.g. `msedge` or `chrome` to use an installed browser.
 * Unset, Playwright's bundled Chromium is used (`playwright install chromium`).
 */
const channel = process.env.E2E_BROWSER_CHANNEL || undefined;
const browser = { ...devices["Desktop Chrome"], channel };

export default defineConfig({
  testDir: "./tests",
  fullyParallel: true,
  forbidOnly: CI,
  retries: CI ? 2 : 0,
  workers: CI ? 2 : undefined,
  timeout: 30_000,
  expect: { timeout: 10_000 },
  reporter: CI
    ? [["github"], ["list"], ["html", { open: "never" }]]
    : [["list"], ["html", { open: "never" }]],
  use: {
    baseURL: BASE_URL,
    locale: "en-US",
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
  },
  projects: [
    { name: "setup", testMatch: /auth\.setup\.ts/ },
    {
      name: "signed-out",
      testDir: "./tests/signed-out",
      use: browser,
    },
    {
      name: "owner",
      testDir: "./tests/owner",
      dependencies: ["setup"],
      use: { ...browser, storageState: STORAGE_STATE.owner },
    },
    {
      name: "viewer",
      testDir: "./tests/viewer",
      dependencies: ["setup"],
      use: { ...browser, storageState: STORAGE_STATE.viewer },
    },
  ],
  webServer: webServers,
});
