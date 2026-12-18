"use client";

import { useTranslations } from "next-intl";

import { Alert } from "@/components/ui/alert";

import type { RunErrorDescription } from "./run-error";

export function RunErrorAlert({ error }: { error: RunErrorDescription | null }) {
  const t = useTranslations("agents.errors");
  if (!error) {
    return null;
  }
  return <Alert tone="danger">{error.kind === "translated" ? t(error.key) : error.message}</Alert>;
}
