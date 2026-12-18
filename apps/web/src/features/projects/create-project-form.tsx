"use client";

import { useState, type FormEvent } from "react";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { TextField } from "@/components/ui/text-field";
import { projectsApi } from "@/lib/api";

import { describeActionError } from "../settings/action-error";
import type { Feedback } from "../settings/action-feedback";

import { normalizeProjectKey, validateNewProject, type ProjectField, type ProjectFieldErrors } from "./validation";

const FIELDS: readonly ProjectField[] = ["key", "name", "description"];

interface CreateProjectFormProps {
  workspaceId: string;
  onDone: (feedback: Feedback) => void;
}

export function CreateProjectForm({ workspaceId, onDone }: CreateProjectFormProps) {
  const t = useTranslations("settings.projects");
  const [errors, setErrors] = useState<ProjectFieldErrors>({});
  const [pending, setPending] = useState(false);

  async function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = event.currentTarget;
    const data = new FormData(form);
    const values = Object.fromEntries(FIELDS.map((field) => [field, String(data.get(field) ?? "")])) as Record<
      ProjectField,
      string
    >;

    const found = validateNewProject(values);
    setErrors(found);
    const firstInvalid = FIELDS.find((field) => found[field] !== undefined);
    if (firstInvalid) {
      const input = form.elements.namedItem(firstInvalid);
      if (input instanceof HTMLElement) {
        input.focus();
      }
      return;
    }

    const key = normalizeProjectKey(values.key);
    setPending(true);
    try {
      await projectsApi.create(workspaceId, {
        key,
        name: values.name.trim(),
        description: values.description.trim(),
      });
      form.reset();
      onDone({ tone: "success", message: t("feedback.created", { key }) });
    } catch (error) {
      onDone({ tone: "danger", error: describeActionError(error, { conflict: "keyTaken" }) });
    } finally {
      setPending(false);
    }
  }

  return (
    <form onSubmit={handleSubmit} noValidate className="flex flex-col gap-4">
      <div className="grid gap-4 sm:grid-cols-[16rem_minmax(0,1fr)]">
        <TextField
          label={t("create.key")}
          name="key"
          autoComplete="off"
          autoCapitalize="characters"
          spellCheck={false}
          maxLength={10}
          required
          className="font-mono uppercase"
          hint={t("create.keyHint")}
          error={errors.key && t(`validation.${errors.key}`)}
        />
        <TextField
          label={t("create.name")}
          name="name"
          autoComplete="off"
          required
          error={errors.name && t(`validation.${errors.name}`)}
        />
      </div>
      <TextField
        label={t("create.description")}
        name="description"
        autoComplete="off"
        hint={t("create.descriptionHint")}
        error={errors.description && t(`validation.${errors.description}`)}
      />
      <div>
        <Button type="submit" disabled={pending}>
          {pending ? t("create.submitting") : t("create.submit")}
        </Button>
      </div>
    </form>
  );
}
