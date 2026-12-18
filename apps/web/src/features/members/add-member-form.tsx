"use client";

import { useState, type FormEvent } from "react";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { SelectField } from "@/components/ui/select-field";
import { TextField } from "@/components/ui/text-field";
import { workspacesApi, type Role } from "@/lib/api";

import { describeActionError } from "../settings/action-error";
import type { Feedback } from "../settings/action-feedback";

import { defaultNewMemberRole } from "./member-actions";

// Same loose rule as the sign-up form; the API has the final say.
const EMAIL_PATTERN = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

interface AddMemberFormProps {
  workspaceId: string;
  roles: readonly Role[];
  onDone: (feedback: Feedback) => Promise<void> | void;
}

export function AddMemberForm({ workspaceId, roles, onDone }: AddMemberFormProps) {
  const t = useTranslations("settings.members");
  const tRoles = useTranslations("roles");
  const [emailError, setEmailError] = useState<string | undefined>();
  const [pending, setPending] = useState(false);

  async function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = event.currentTarget;
    const data = new FormData(form);
    const email = String(data.get("email") ?? "").trim();
    const role = String(data.get("role") ?? "") as Role;

    if (email === "" || !EMAIL_PATTERN.test(email)) {
      setEmailError(t(email === "" ? "validation.emailRequired" : "validation.emailInvalid"));
      const input = form.elements.namedItem("email");
      if (input instanceof HTMLElement) {
        input.focus();
      }
      return;
    }
    setEmailError(undefined);

    setPending(true);
    try {
      await workspacesApi.addMember(workspaceId, { email, role });
      form.reset();
      await onDone({ tone: "success", message: t("feedback.added", { email, role: tRoles(role) }) });
    } catch (error) {
      await onDone({ tone: "danger", error: describeActionError(error, { notFound: "userNotFound" }) });
    } finally {
      setPending(false);
    }
  }

  return (
    <form onSubmit={handleSubmit} noValidate className="grid gap-4 sm:grid-cols-[minmax(0,1fr)_12rem_auto] sm:items-end">
      <TextField
        label={t("add.email")}
        name="email"
        type="email"
        autoComplete="off"
        inputMode="email"
        required
        error={emailError}
      />
      <SelectField
        label={t("add.role")}
        name="role"
        defaultValue={defaultNewMemberRole(roles)}
        options={roles.map((role) => ({ value: role, label: tRoles(role) }))}
      />
      <Button type="submit" disabled={pending}>
        {pending ? t("add.submitting") : t("add.submit")}
      </Button>
    </form>
  );
}
