"use client";

import { useTranslations } from "next-intl";

import type { AccountSummary } from "./account";
import { AccountBlock } from "./account-block";
import { Logo } from "./logo";
import { NavSectionList } from "./nav-sections";

/** Desktop navigation: a fixed vertical rail with the logo on top and the account at the bottom. */
export function NavRail({ account }: { account: AccountSummary | null }) {
  const t = useTranslations();

  return (
    <aside className="fixed inset-y-0 left-0 z-30 hidden w-rail flex-col items-center border-r border-line bg-surface py-4 md:flex">
      <Logo label={t("app.name")} />
      <nav aria-label={t("nav.ariaLabel")} className="mt-5 flex w-full flex-1 flex-col overflow-y-auto px-2 pb-3">
        <NavSectionList section="primary" variant="rail" />
        <hr className="mx-3 my-3 border-line" />
        <NavSectionList section="secondary" variant="rail" />
        <div className="mt-auto pt-3">
          <NavSectionList section="footer" variant="rail" />
        </div>
      </nav>
      <AccountBlock account={account} variant="rail" />
    </aside>
  );
}
