"use client";

import { useTranslations } from "next-intl";

import { Alert } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";

import { ActionFeedback } from "../settings/action-feedback";

import type { useCaseSave } from "./use-case-save";

type Failure = ReturnType<typeof useCaseSave>["failure"];

/** Why the last save failed. A version conflict offers to load the other person's changes. */
export function SaveFailure({ failure, onReload }: { failure: Failure; onReload?: () => void }) {
  const t = useTranslations("testCases.form");

  if (!failure) {
    return null;
  }
  if (failure.code === "version_conflict" && onReload) {
    return (
      <div
        role="alert"
        className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-warning/60 bg-warning/10 px-4 py-3"
      >
        <p className="text-sm text-fg">{t("conflict")}</p>
        <Button size="sm" variant="secondary" onClick={onReload}>
          {t("reload")}
        </Button>
      </div>
    );
  }
  if (failure.code === "validation_failed") {
    return <Alert tone="danger">{t("fixFields")}</Alert>;
  }
  return <ActionFeedback feedback={{ tone: "danger", error: failure.error }} />;
}
