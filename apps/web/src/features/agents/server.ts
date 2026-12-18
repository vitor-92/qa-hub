import "server-only";

import type { AgentProvider, AgentRun, AgentRunSummary } from "@/lib/api";
import { ApiError } from "@/lib/api";
import { fetchAgentRun, fetchAgentRuns, fetchProviders } from "@/lib/api/server";

/** Providers, or none when the agents service is down or not configured. */
export async function loadProviders(
  sessionToken: string,
  workspaceId: string,
): Promise<{ providers: AgentProvider[]; unavailable: boolean }> {
  try {
    return { providers: await fetchProviders(sessionToken, workspaceId), unavailable: false };
  } catch {
    return { providers: [], unavailable: true };
  }
}

export async function loadRecentRuns(sessionToken: string, workspaceId: string, query: string): Promise<AgentRunSummary[]> {
  try {
    return (await fetchAgentRuns(sessionToken, workspaceId, query)).items;
  } catch {
    return [];
  }
}

/** The run named by `?run=`, or `null` when it is missing or not in this workspace. */
export async function loadRun(sessionToken: string, workspaceId: string, runId: unknown): Promise<AgentRun | null> {
  if (typeof runId !== "string" || !/^[0-9a-f-]{36}$/i.test(runId)) {
    return null;
  }
  try {
    return await fetchAgentRun(sessionToken, workspaceId, runId);
  } catch (error) {
    if (error instanceof ApiError && error.status === 404) {
      return null;
    }
    throw error;
  }
}
