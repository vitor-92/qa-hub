"use client";

import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { TextField } from "@/components/ui/text-field";
import { authApi } from "@/lib/api";

import { FormError } from "./form-error";
import { useAuthForm } from "./use-auth-form";
import { validateLogin } from "./validation";

const FIELDS = ["email", "password"] as const;

export function LoginForm({ redirectTo }: { redirectTo: string }) {
  const t = useTranslations("auth");
  const { fieldErrors, formError, pending, handleSubmit } = useAuthForm({
    fields: FIELDS,
    validate: validateLogin,
    submit: authApi.login,
    redirectTo,
  });

  return (
    // method="post" keeps credentials out of the URL if someone submits before
    // the page hydrates; the submit handler always prevents the native post.
    <form method="post" onSubmit={handleSubmit} noValidate className="flex flex-col gap-4">
      <FormError error={formError} />
      <TextField
        label={t("fields.email")}
        name="email"
        type="email"
        autoComplete="email"
        inputMode="email"
        required
        error={fieldErrors.email && t(`validation.${fieldErrors.email}`)}
      />
      <TextField
        label={t("fields.password")}
        name="password"
        type="password"
        autoComplete="current-password"
        required
        error={fieldErrors.password && t(`validation.${fieldErrors.password}`)}
      />
      <Button type="submit" fullWidth disabled={pending} className="mt-2">
        {pending ? t("login.submitting") : t("login.submit")}
      </Button>
    </form>
  );
}
