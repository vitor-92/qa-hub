import type { PlaywrightTestConfig } from "@playwright/test";

import { API_URL, BASE_URL, REPO_ROOT } from "./support/env";

const CI = Boolean(process.env.CI);

/**
 * The API and the web app the suite runs against. Locally, servers that are
 * already running are reused. Commands can be overridden:
 * - `E2E_API_CMD`: for example a prebuilt binary (`target/release/qa-hub-api`).
 *   Defaults to `cargo run`, which reads the repository's `.env`.
 * - `E2E_WEB_CMD`: defaults to `next start` on CI (needs `pnpm build` first)
 *   and to `next dev` locally.
 */
export const webServers: PlaywrightTestConfig["webServer"] = [
  {
    name: "api",
    command: process.env.E2E_API_CMD ?? "cargo run -q -p qa-hub-api",
    cwd: REPO_ROOT,
    url: `${API_URL}/health`,
    reuseExistingServer: !CI,
    // A cold `cargo run` compiles the API first.
    timeout: 300_000,
    stdout: "ignore",
    stderr: "pipe",
  },
  {
    name: "web",
    command: process.env.E2E_WEB_CMD ?? `pnpm --filter @qa-hub/web ${CI ? "start" : "dev"}`,
    cwd: REPO_ROOT,
    url: `${BASE_URL}/login`,
    reuseExistingServer: !CI,
    timeout: 180_000,
    stdout: "ignore",
    stderr: "pipe",
  },
];
