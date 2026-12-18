"use client";

import { useFormStatus } from "react-dom";
import { LogOut } from "lucide-react";
import { useTranslations } from "next-intl";

import { signOut } from "@/lib/auth/actions";
import { cn } from "@/lib/cn";

interface SignOutButtonProps {
  /** `icon`: icon only, for the rail. `full`: icon and text. */
  variant: "icon" | "full";
}

function SubmitButton({ variant }: SignOutButtonProps) {
  const t = useTranslations("account");
  const { pending } = useFormStatus();
  const label = pending ? t("signingOut") : t("signOut");

  return (
    <button
      type="submit"
      disabled={pending}
      aria-label={variant === "icon" ? label : undefined}
      title={variant === "icon" ? label : undefined}
      className={cn(
        "flex items-center gap-2 rounded-lg text-fg-muted transition-colors hover:bg-surface-raised hover:text-fg disabled:opacity-60",
        variant === "icon" ? "size-9 justify-center" : "px-3 py-2 text-sm font-medium",
      )}
    >
      <LogOut aria-hidden className="size-4" />
      {variant === "full" ? <span>{label}</span> : null}
    </button>
  );
}

/** Signs out through a server action, so it also works before the page has hydrated. */
export function SignOutButton({ variant }: SignOutButtonProps) {
  return (
    <form action={signOut}>
      <SubmitButton variant={variant} />
    </form>
  );
}
