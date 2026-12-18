"use client";

import { useTranslations } from "next-intl";

import { Alert } from "@/components/ui/alert";

import type { ActionErrorDescription } from "./action-error";

/** The outcome of the last action on a settings page. */
export type Feedback =
  | { tone: "danger"; error: ActionErrorDescription }
  | { tone: "success"; message: string }
  | null;

/** Shows the outcome of the last action. Renders nothing before the first one. */
export function ActionFeedback({ feedback, className }: { feedback: Feedback; className?: string }) {
  const t = useTranslations("settings.errors");

  if (!feedback) {
    return null;
  }
  if (feedback.tone === "success") {
    return (
      <Alert tone="success" className={className}>
        {feedback.message}
      </Alert>
    );
  }

  const { error } = feedback;
  return (
    <Alert tone="danger" className={className}>
      {error.kind === "translated" ? t(error.key) : error.message}
    </Alert>
  );
}
