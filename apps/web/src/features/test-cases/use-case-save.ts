"use client";

import { useState, useTransition } from "react";
import { useTranslations } from "next-intl";

import { ApiError } from "@/lib/api";

import { describeActionError, type ActionErrorDescription } from "../settings/action-error";

import { draftProblems, type CaseDraft } from "./draft";
import type { FieldErrors } from "./case-editor";

export type CaseTab = "details" | "steps" | "links";

/** The tab that holds a field, so a failed save can show the first problem. */
export function tabOfField(field: string): CaseTab {
  if (field.startsWith("steps")) {
    return "steps";
  }
  if (field.startsWith("links")) {
    return "links";
  }
  return "details";
}

/**
 * Runs a save of a case form: checks the draft first, then calls `save`, and
 * turns a validation failure from the API into messages next to the fields.
 */
export function useCaseSave() {
  const t = useTranslations("testCases.form.problems");
  const [pending, startTransition] = useTransition();
  const [errors, setErrors] = useState<FieldErrors>({});
  const [failure, setFailure] = useState<{ error: ActionErrorDescription; code: string | null } | null>(null);

  function submit(draft: CaseDraft, save: () => Promise<void>, onInvalid: (tab: CaseTab) => void) {
    const problems = draftProblems(draft);
    const fields = Object.keys(problems);
    if (fields.length > 0) {
      setErrors(Object.fromEntries(Object.entries(problems).map(([field, problem]) => [field, t(problem)])));
      setFailure(null);
      onInvalid(tabOfField(fields[0]!));
      return;
    }

    setErrors({});
    setFailure(null);
    startTransition(async () => {
      try {
        await save();
      } catch (cause) {
        if (cause instanceof ApiError && cause.fields.length > 0) {
          setErrors(Object.fromEntries(cause.fields.map((field) => [field.field, field.message])));
          onInvalid(tabOfField(cause.fields[0]!.field));
        }
        setFailure({
          error: describeActionError(cause),
          code: cause instanceof ApiError ? cause.code : null,
        });
      }
    });
  }

  function clear() {
    setErrors({});
    setFailure(null);
  }

  return { pending, errors, failure, submit, clear };
}
