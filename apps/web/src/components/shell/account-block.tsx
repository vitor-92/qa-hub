"use client";

import { useTranslations } from "next-intl";

import { WorkspaceSwitcher } from "@/features/workspaces/workspace-switcher";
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

/** The workspace switcher, or a plain "–" while the account cannot be loaded. */
function Workspace({ account, variant }: AccountBlockProps) {
  const t = useTranslations("account");

  if (!account) {
    return (
      <p className="text-[0.6875rem] font-medium text-fg-subtle">
        <span className="sr-only">{t("workspace")}: </span>–
      </p>
    );
  }

  return (
    <WorkspaceSwitcher
      workspaces={account.workspaces}
      activeWorkspaceId={account.activeWorkspaceId}
      variant={variant}
    />
  );
}

/** Active workspace, signed-in user and the sign-out action. */
export function AccountBlock({ account, variant }: AccountBlockProps) {
  if (variant === "rail") {
    return (
      <div className="flex w-full flex-col items-center gap-2 border-t border-line px-2 pt-3">
        <Workspace account={account} variant="rail" />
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
        <Workspace account={account} variant="list" />
      </div>
      <SignOutButton variant="full" />
    </div>
  );
}
