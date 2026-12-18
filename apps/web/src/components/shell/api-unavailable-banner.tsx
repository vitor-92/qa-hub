"use client";

import { useTransition } from "react";
import { useRouter } from "next/navigation";
import { TriangleAlert } from "lucide-react";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";

/** Shown when the API cannot be reached, so the shell still renders and says why data is missing. */
export function ApiUnavailableBanner() {
  const t = useTranslations("apiUnavailable");
  const router = useRouter();
  const [pending, startTransition] = useTransition();

  return (
    <div role="alert" className="mb-8 flex flex-wrap items-center gap-4 rounded-xl border border-warning bg-surface p-4">
      <TriangleAlert aria-hidden className="size-5 shrink-0 text-warning" />
      <div className="min-w-0 flex-1 basis-64">
        <p className="text-sm font-semibold text-fg">{t("title")}</p>
        <p className="mt-0.5 text-sm text-fg-muted">{t("body")}</p>
      </div>
      <Button variant="secondary" disabled={pending} onClick={() => startTransition(() => router.refresh())}>
        {t("retry")}
      </Button>
    </div>
  );
}
