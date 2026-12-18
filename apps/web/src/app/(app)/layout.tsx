import type { ReactNode } from "react";

import { toAccountSummary } from "@/components/shell/account";
import { AppShell } from "@/components/shell/app-shell";
import { requireMe } from "@/lib/auth/session";

/** Everything behind sign-in. Loads the user once and frames the page with the shell. */
export default async function AppLayout({ children }: { children: ReactNode }) {
  const me = await requireMe();

  return <AppShell account={me ? toAccountSummary(me) : null}>{children}</AppShell>;
}
