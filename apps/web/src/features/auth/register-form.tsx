"use client";

import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { TextField } from "@/components/ui/text-field";
import { authApi } from "@/lib/api";

import { FormError } from "./form-error";
import { useAuthForm } from "./use-auth-form";
import { validateRegister } from "./validation";

const FIELDS = ["name", "email", "password"] as const;

export function RegisterForm() {
  const t = useTranslations("auth");
  const { fieldErrors, formError, pending, handleSubmit } = useAuthForm({
    fields: FIELDS,
    validate: validateRegister,
    submit: authApi.register,
    redirectTo: "/",
  });

  return (
    // method="post" keeps credentials out of the URL if someone submits before
    // the page hydrates; the submit handler always prevents the native post.
    <form method="post" onSubmit={handleSubmit} noValidate className="flex flex-col gap-4">
      <FormError error={formError} />
      <TextField
        label={t("fields.name")}
        name="name"
        autoComplete="name"
        required
        error={fieldErrors.name && t(`validation.${fieldErrors.name}`)}
      />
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
        autoComplete="new-password"
        required
        hint={t("fields.passwordHint")}
        error={fieldErrors.password && t(`validation.${fieldErrors.password}`)}
      />
      <Button type="submit" fullWidth disabled={pending} className="mt-2">
        {pending ? t("register.submitting") : t("register.submit")}
      </Button>
    </form>
  );
}
