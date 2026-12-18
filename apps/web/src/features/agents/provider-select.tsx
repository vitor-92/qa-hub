"use client";

import { useTranslations } from "next-intl";

import { SelectField } from "@/components/ui/select-field";
import type { AgentProvider } from "@/lib/api";

interface ProviderSelectProps {
  providers: readonly AgentProvider[];
  value: string;
  onChange: (id: string) => void;
  /** Only providers that can read repositories. */
  repository?: boolean;
  disabled?: boolean;
}

/** The provider a run uses. Providers that cannot run now are listed but marked. */
export function ProviderSelect({ providers, value, onChange, repository = false, disabled }: ProviderSelectProps) {
  const t = useTranslations("agents.form");
  const options = providers
    .filter((provider) => !repository || provider.repository_access)
    .map((provider) => ({
      value: provider.id,
      label: provider.available ? provider.label : t("providerUnavailable", { provider: provider.label }),
    }));
  return (
    <SelectField
      label={t("provider")}
      value={value}
      disabled={disabled || options.length === 0}
      options={options.length > 0 ? options : [{ value: "", label: t("noProviders") }]}
      onChange={(event) => onChange(event.target.value)}
    />
  );
}

/** The provider to preselect: the first available one. */
export function defaultProvider(providers: readonly AgentProvider[], repository = false): string {
  const usable = providers.filter((provider) => !repository || provider.repository_access);
  return (usable.find((provider) => provider.available) ?? usable[0])?.id ?? "";
}
