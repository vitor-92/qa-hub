import path from "node:path";

import type { PlaywrightTestConfig } from "@playwright/test";

import {
  AGENTS_TOKEN,
  AGENTS_URL,
  API_URL,
  ATLASSIAN_URL,
  BASE_URL,
  INTEGRATIONS_ENCRYPTION_KEY,
  REPO_ROOT,
} from "./support/env";

const CI = Boolean(process.env.CI);

/**
 * The API and the web app the suite runs against. Locally, servers that are
 * already running are reused. Commands can be overridden:
 * - `E2E_API_CMD`: for example a prebuilt binary (`target/release/qa-hub-api`).
 *   Defaults to `cargo run`, which reads the repository's `.env`.
 * - `E2E_WEB_CMD`: defaults to `next start` on CI (needs `pnpm build` first)
 *   and to `next dev` locally.
 *
 * The agents service always runs in replay mode: recorded runs instead of a
 * model, and repository tasks read a bundled fixture instead of cloning, so
 * the suite is free, deterministic and offline. Its static analysis uses the
 * `qa-analyze` binary from `target/` (`cargo build -p qa-hub-repo-analyzer`).
 *
 * Jira and Confluence are a mock site (`mock-atlassian/server.mts`). The API
 * gets a test encryption key and INTEGRATIONS_ALLOW_INSECURE_BASE_URL=true,
 * the test-only switch that lets it accept the mock's http://127.0.0.1 URL.
 */
const agentsPort = new URL(AGENTS_URL).port || "4100";
const atlassianPort = new URL(ATLASSIAN_URL).port || "4150";
export const webServers: PlaywrightTestConfig["webServer"] = [
  {
    name: "api",
    command: process.env.E2E_API_CMD ?? "cargo run -q -p qa-hub-api",
    cwd: REPO_ROOT,
    url: `${API_URL}/health`,
    env: {
      AGENTS_URL,
      AGENTS_TOKEN,
      INTEGRATIONS_ENCRYPTION_KEY,
      INTEGRATIONS_ALLOW_INSECURE_BASE_URL: "true",
      PUBLIC_WEB_URL: BASE_URL,
    },
    reuseExistingServer: !CI,
    // A cold `cargo run` compiles the API first.
    timeout: 300_000,
    stdout: "ignore",
    stderr: "pipe",
  },
  {
    name: "agents",
    command: "pnpm --filter @qa-hub/agents start",
    cwd: REPO_ROOT,
    url: `${AGENTS_URL}/health`,
    env: {
      AGENTS_PORT: agentsPort,
      AGENTS_TOKEN,
      QA_HUB_REPLAY: "true",
      QA_HUB_REPLAY_DELAY_MS: "50",
      QA_HUB_REPLAY_SKIP_CLONE: "true",
    },
    reuseExistingServer: !CI,
    timeout: 60_000,
    stdout: "ignore",
    stderr: "pipe",
  },
  {
    name: "atlassian",
    command: "node mock-atlassian/server.mts",
    cwd: path.resolve(__dirname),
    url: `${ATLASSIAN_URL}/__mock/health`,
    env: { MOCK_ATLASSIAN_PORT: atlassianPort },
    reuseExistingServer: !CI,
    timeout: 30_000,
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
