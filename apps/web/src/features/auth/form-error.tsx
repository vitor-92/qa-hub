"use client";

import { useTranslations } from "next-intl";

import type { AuthErrorDescription } from "./auth-error";

/** Announces why the form could not be submitted. Renders nothing when there is no error. */
export function FormError({ error }: { error: AuthErrorDescription | null }) {
  const t = useTranslations("auth.errors");

  if (!error) {
    return null;
  }

  return (
    <p role="alert" className="rounded-lg border border-danger bg-danger-soft px-3 py-2.5 text-sm text-fg">
      {error.kind === "translated" ? t(error.key) : error.message}
    </p>
  );
}
