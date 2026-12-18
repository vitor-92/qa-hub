"use client";

import { useId, useRef } from "react";
import { Menu, X } from "lucide-react";
import { useTranslations } from "next-intl";

import type { AccountSummary } from "./account";
import { AccountBlock } from "./account-block";
import { Logo } from "./logo";
import { NavSectionList } from "./nav-sections";

const iconButton =
  "grid size-10 place-items-center rounded-lg text-fg-muted transition-colors hover:bg-surface-raised hover:text-fg";

/**
 * Navigation below the `md` breakpoint: a top bar that opens a drawer. The
 * drawer is a native modal `<dialog>`, which handles the focus trap, the Escape
 * key and making the rest of the page inert.
 */
export function MobileNav({ account }: { account: AccountSummary | null }) {
  const t = useTranslations();
  const dialogRef = useRef<HTMLDialogElement>(null);
  const titleId = useId();

  const open = () => dialogRef.current?.showModal();
  const close = () => dialogRef.current?.close();

  return (
    <div className="sticky top-0 z-30 flex items-center gap-3 border-b border-line bg-surface px-4 py-2.5 md:hidden">
      <Logo label={t("app.name")} />
      <p className="flex-1 text-sm font-semibold text-fg">{t("app.name")}</p>
      <button type="button" onClick={open} aria-label={t("nav.openMenu")} aria-haspopup="dialog" className={iconButton}>
        <Menu aria-hidden className="size-5" />
      </button>

      <dialog
        ref={dialogRef}
        aria-labelledby={titleId}
        // A click that lands on the dialog element itself is a click on the backdrop.
        onClick={(event) => {
          if (event.target === event.currentTarget) {
            close();
          }
        }}
        className="fixed inset-y-0 left-0 m-0 h-dvh max-h-dvh w-72 max-w-[85vw] flex-col border-r border-line bg-surface p-0 text-fg open:flex"
      >
        <div className="flex items-center justify-between px-4 py-2.5">
          <h2 id={titleId} className="text-sm font-semibold text-fg">
            {t("nav.menuTitle")}
          </h2>
          <button type="button" onClick={close} aria-label={t("nav.closeMenu")} className={iconButton}>
            <X aria-hidden className="size-5" />
          </button>
        </div>
        <nav aria-label={t("nav.ariaLabel")} className="flex flex-1 flex-col overflow-y-auto px-3 pb-3">
          <NavSectionList section="primary" variant="list" onNavigate={close} />
          <hr className="my-3 border-line" />
          <NavSectionList section="secondary" variant="list" onNavigate={close} />
          <div className="mt-auto pt-3">
            <NavSectionList section="footer" variant="list" onNavigate={close} />
          </div>
        </nav>
        <AccountBlock account={account} variant="list" />
      </dialog>
    </div>
  );
}
