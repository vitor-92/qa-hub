import type { Me } from "@/lib/api";
import { getActiveMembership } from "@/lib/auth/session";
import { getInitials } from "@/lib/initials";

/** What the shell shows about the signed-in user. Plain data, safe to hand to client components. */
export interface AccountSummary {
  name: string;
  email: string;
  initials: string;
  workspaceName: string | null;
}

export function toAccountSummary(me: Me): AccountSummary {
  return {
    name: me.user.name,
    email: me.user.email,
    initials: getInitials(me.user.name),
    workspaceName: getActiveMembership(me)?.workspace.name ?? null,
  };
}
