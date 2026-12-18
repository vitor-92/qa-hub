import path from "node:path";

/** Where the web app under test is served. The API is reached through its `/api` rewrite. */
export const BASE_URL = process.env.E2E_BASE_URL ?? "http://127.0.0.1:3100";

/** The API itself, used only to know when it is up. */
export const API_URL = process.env.E2E_API_URL ?? "http://127.0.0.1:4000";

/** The agents service. The suite starts it in replay mode: no model is called. */
export const AGENTS_URL = process.env.E2E_AGENTS_URL ?? "http://127.0.0.1:4100";

/**
 * The token the API and the agents service share. A fixed test value: the
 * replay service it guards runs only for the suite.
 */
export const AGENTS_TOKEN = process.env.E2E_AGENTS_TOKEN ?? "e2e-agents-token-not-a-secret";

/**
 * The mock Atlassian site (`mock-atlassian/server.mts`) the suite connects
 * workspaces to. No test ever calls a real Atlassian site.
 */
export const ATLASSIAN_URL = process.env.E2E_ATLASSIAN_URL ?? "http://127.0.0.1:4150";

/**
 * The key the API encrypts stored Atlassian tokens with during the suite:
 * 32 fixed bytes, base64. Test-only, like the mock it protects tokens for.
 */
export const INTEGRATIONS_ENCRYPTION_KEY =
  process.env.E2E_INTEGRATIONS_ENCRYPTION_KEY ?? Buffer.from("e2e-only-key-not-a-secret-012345").toString("base64");

export const REPO_ROOT = path.resolve(__dirname, "..", "..", "..");

const AUTH_DIR = path.resolve(__dirname, "..", ".auth");

/** Signed-in browser states written by `tests/auth.setup.ts`. */
export const STORAGE_STATE = {
  owner: path.join(AUTH_DIR, "owner.json"),
  viewer: path.join(AUTH_DIR, "viewer.json"),
} as const;

/** Accounts and ids created by the setup project for this run. */
export const RUN_FILE = path.join(AUTH_DIR, "run.json");
