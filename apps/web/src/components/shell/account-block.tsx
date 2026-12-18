"use client";

import { useTranslations } from "next-intl";

import { cn } from "@/lib/cn";

import type { AccountSummary } from "./account";
import { SignOutButton } from "./sign-out-button";

interface AccountBlockProps {
  /** `null` while the API is unreachable and the account cannot be loaded. */
  account: AccountSummary | null;
  variant: "rail" | "list";
}

function Avatar({ account }: { account: AccountSummary | null }) {
  return (
    <span
      title={account?.name}
      className="grid size-9 shrink-0 place-items-center rounded-full border border-line-strong bg-surface-raised text-xs font-semibold text-fg"
    >
      <span aria-hidden>{account?.initials ?? "–"}</span>
      {account ? <span className="sr-only">{account.name}</span> : null}
    </span>
  );
}

/** Active workspace, signed-in user and the sign-out action. */
export function AccountBlock({ account, variant }: AccountBlockProps) {
  const t = useTranslations("account");
  // Without account data the workspace is unknown, which is not the same as having none.
  const workspaceName = account ? (account.workspaceName ?? t("noWorkspace")) : "–";

  if (variant === "rail") {
    return (
      <div className="flex w-full flex-col items-center gap-2 border-t border-line px-2 pt-3">
        <p title={workspaceName} className="max-w-full truncate text-[0.6875rem] font-medium text-fg-subtle">
          <span className="sr-only">{t("workspace")}: </span>
          {workspaceName}
        </p>
        <Avatar account={account} />
        <SignOutButton variant="icon" />
      </div>
    );
  }

  return (
    <div className="flex items-center gap-3 border-t border-line p-4">
      <Avatar account={account} />
      <div className={cn("min-w-0 flex-1", !account && "text-fg-subtle")}>
        <p className="truncate text-sm font-medium text-fg">{account?.name ?? "–"}</p>
        <p className="truncate text-xs text-fg-subtle">
          <span className="sr-only">{t("workspace")}: </span>
          {workspaceName}
        </p>
      </div>
      <SignOutButton variant="full" />
    </div>
  );
}
