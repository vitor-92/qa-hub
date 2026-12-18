import { defineConfig, devices } from "@playwright/test";

import { BASE_URL } from "./support/env";
import { webServers } from "./web-servers";

/** README screenshots of the seeded demo workspace, at a fixed desktop size. */
export default defineConfig({
  testDir: "./screenshots",
  fullyParallel: false,
  workers: 1,
  reporter: [["list"]],
  timeout: 60_000,
  use: {
    ...devices["Desktop Chrome"],
    channel: process.env.E2E_BROWSER_CHANNEL || undefined,
    baseURL: BASE_URL,
    locale: "en-US",
    colorScheme: "dark",
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
  },
  webServer: webServers,
});
