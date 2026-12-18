import type { Me, Membership } from "@/lib/api";
import { getInitials } from "@/lib/initials";

/** What the shell shows about the signed-in user. Plain data, safe to hand to client components. */
export interface AccountSummary {
  name: string;
  email: string;
  initials: string;
  workspaceName: string | null;
  activeWorkspaceId: string | null;
  workspaces: { id: string; name: string; role: Membership["role"] }[];
}

export function toAccountSummary(me: Me, active: Membership | null): AccountSummary {
  return {
    name: me.user.name,
    email: me.user.email,
    initials: getInitials(me.user.name),
    workspaceName: active?.workspace.name ?? null,
    activeWorkspaceId: active?.workspace.id ?? null,
    workspaces: me.memberships.map((membership) => ({
      id: membership.workspace.id,
      name: membership.workspace.name,
      role: membership.role,
    })),
  };
}
