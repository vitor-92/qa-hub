"use client";

import { useState, type FormEvent } from "react";
import type { Route } from "next";
import { useRouter } from "next/navigation";

import { describeAuthError, type AuthErrorDescription } from "./auth-error";
import type { FieldErrors } from "./validation";

interface UseAuthFormOptions<TField extends string> {
  /** Field names in the order they appear, used to read the form and focus the first invalid one. */
  fields: readonly TField[];
  validate: (values: Record<TField, string>) => FieldErrors<TField>;
  submit: (values: Record<TField, string>) => Promise<unknown>;
  /** Where to go once the API has set the session cookie. */
  redirectTo: string;
}

interface AuthFormState<TField extends string> {
  fieldErrors: FieldErrors<TField>;
  formError: AuthErrorDescription | null;
  pending: boolean;
  handleSubmit: (event: FormEvent<HTMLFormElement>) => Promise<void>;
}

/** Shared submit flow of the sign-in and sign-up forms: validate, call the API, redirect or report. */
export function useAuthForm<TField extends string>({
  fields,
  validate,
  submit,
  redirectTo,
}: UseAuthFormOptions<TField>): AuthFormState<TField> {
  const router = useRouter();
  const [fieldErrors, setFieldErrors] = useState<FieldErrors<TField>>({});
  const [formError, setFormError] = useState<AuthErrorDescription | null>(null);
  const [pending, setPending] = useState(false);

  async function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = event.currentTarget;
    const data = new FormData(form);

    const values = Object.fromEntries(
      fields.map((field) => {
        const raw = data.get(field);
        const text = typeof raw === "string" ? raw : "";
        // Passwords are sent exactly as typed; everything else is trimmed.
        return [field, field === "password" ? text : text.trim()];
      }),
    ) as Record<TField, string>;

    const errors = validate(values);
    setFieldErrors(errors);
    setFormError(null);

    const firstInvalid = fields.find((field) => errors[field] !== undefined);
    if (firstInvalid !== undefined) {
      const input = form.elements.namedItem(firstInvalid);
      if (input instanceof HTMLElement) {
        input.focus();
      }
      return;
    }

    setPending(true);
    try {
      await submit(values);
    } catch (error) {
      setFormError(describeAuthError(error));
      setPending(false);
      return;
    }

    // Stay in the pending state while the navigation happens.
    router.replace(redirectTo as Route);
    router.refresh();
  }

  return { fieldErrors, formError, pending, handleSubmit };
}
