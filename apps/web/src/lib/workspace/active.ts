import type { Membership } from "@/lib/api";

/** Cookie that remembers which workspace the browser is working in. */
export const WORKSPACE_COOKIE = "qa_workspace";

/**
 * The workspace to show: the one named by the cookie when the user still
 * belongs to it, otherwise their first workspace. The cookie is never trusted
 * on its own, so a stale or tampered value cannot point at someone else's
 * workspace (and the API would refuse it anyway).
 */
export function pickActiveMembership(
  memberships: readonly Membership[],
  selectedWorkspaceId: string | null | undefined,
): Membership | null {
  const selected = memberships.find((membership) => membership.workspace.id === selectedWorkspaceId);
  return selected ?? memberships[0] ?? null;
}
