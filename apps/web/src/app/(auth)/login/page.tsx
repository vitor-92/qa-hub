import type { Metadata } from "next";
import { getTranslations } from "next-intl/server";

import { AuthCard } from "@/features/auth/auth-card";
import { LoginForm } from "@/features/auth/login-form";
import { safeNextPath } from "@/lib/auth/route-guard";

export async function generateMetadata(): Promise<Metadata> {
  const t = await getTranslations("auth.login");
  return { title: t("submit") };
}

interface LoginPageProps {
  searchParams: Promise<{ next?: string | string[] }>;
}

export default async function LoginPage({ searchParams }: LoginPageProps) {
  const t = await getTranslations("auth.login");
  const { next } = await searchParams;
  const redirectTo = safeNextPath(typeof next === "string" ? next : null);

  return (
    <AuthCard
      title={t("title")}
      subtitle={t("subtitle")}
      switchPrompt={t("switchPrompt")}
      switchAction={t("switchAction")}
      switchHref="/register"
    >
      <LoginForm redirectTo={redirectTo} />
    </AuthCard>
  );
}
