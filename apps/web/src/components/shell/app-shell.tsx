import type { ReactNode } from "react";
import { getTranslations } from "next-intl/server";

import type { AccountSummary } from "./account";
import { ApiUnavailableBanner } from "./api-unavailable-banner";
import { MobileNav } from "./mobile-nav";
import { NavRail } from "./nav-rail";

interface AppShellProps {
  /** `null` when the API is unreachable; the shell then renders without account data. */
  account: AccountSummary | null;
  children: ReactNode;
}

/** The signed-in frame: navigation rail on desktop, top bar and drawer on small screens. */
export async function AppShell({ account, children }: AppShellProps) {
  const t = await getTranslations("nav");

  return (
    <div className="min-h-dvh md:pl-rail">
      <a
        href="#main"
        className="sr-only focus:not-sr-only focus:fixed focus:left-4 focus:top-4 focus:z-50 focus:rounded-lg focus:bg-accent focus:px-4 focus:py-2 focus:text-sm focus:font-semibold focus:text-on-accent"
      >
        {t("skipToContent")}
      </a>
      <NavRail account={account} />
      <MobileNav account={account} />
      <main id="main" tabIndex={-1} className="mx-auto w-full max-w-7xl px-4 py-6 sm:px-6 md:px-10 md:py-10">
        {account ? null : <ApiUnavailableBanner />}
        {children}
      </main>
    </div>
  );
}
