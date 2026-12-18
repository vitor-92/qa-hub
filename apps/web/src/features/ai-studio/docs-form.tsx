"use client";

import { useState, type FormEvent } from "react";
import { FileText } from "lucide-react";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { SelectField } from "@/components/ui/select-field";
import { TextField } from "@/components/ui/text-field";
import { TextareaField } from "@/components/ui/textarea-field";
import { ProviderSelect, defaultProvider } from "@/features/agents/provider-select";
import type { AgentProvider, StartAgentRunRequest } from "@/lib/api";

const KINDS = ["test_plan", "test_strategy", "release_test_report"] as const;
type Kind = (typeof KINDS)[number];

interface DocsFormProps {
  providers: readonly AgentProvider[];
  pending: boolean;
  onSubmit: (request: StartAgentRunRequest) => void;
}

export function DocsForm({ providers, pending, onSubmit }: DocsFormProps) {
  const t = useTranslations("agents.aiStudio.docs");
  const tForm = useTranslations("agents.form");
  const [kind, setKind] = useState<Kind>("test_plan");
  const [title, setTitle] = useState("");
  const [context, setContext] = useState("");
  const [audience, setAudience] = useState("");
  const [locale, setLocale] = useState<"en" | "pt-BR">("en");
  const [provider, setProvider] = useState(() => defaultProvider(providers));
  const [errors, setErrors] = useState<{ title?: string; context?: string }>({});

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const next = {
      title: title.trim().length < 3 ? t("errors.title") : undefined,
      context: context.trim().length < 20 ? t("errors.context") : undefined,
    };
    setErrors(next);
    if (next.title || next.context) {
      return;
    }
    onSubmit({
      task: "write-test-documentation",
      provider: provider || null,
      label: title.trim(),
      input: {
        kind,
        title: title.trim(),
        context: context.trim(),
        locale,
        ...(audience.trim() ? { audience: audience.trim() } : {}),
      },
    });
  }

  return (
    <form onSubmit={handleSubmit} noValidate className="flex flex-col gap-4" aria-label={t("label")}>
      <div className="grid gap-4 sm:grid-cols-2">
        <SelectField
          label={t("kind")}
          value={kind}
          options={KINDS.map((value) => ({ value, label: t(`kinds.${value}`) }))}
          onChange={(event) => setKind(event.target.value as Kind)}
        />
        <SelectField
          label={tForm("language")}
          value={locale}
          options={[
            { value: "en", label: tForm("languages.en") },
            { value: "pt-BR", label: tForm("languages.ptBR") },
          ]}
          onChange={(event) => setLocale(event.target.value as "en" | "pt-BR")}
        />
      </div>
      <TextField
        label={t("title")}
        name="doc-title"
        value={title}
        maxLength={200}
        placeholder={t("titlePlaceholder")}
        error={errors.title}
        onChange={(event) => setTitle(event.target.value)}
      />
      <TextareaField
        label={t("context")}
        hint={t("contextHint")}
        rows={6}
        value={context}
        error={errors.context}
        onChange={(event) => setContext(event.target.value)}
      />
      <div className="grid gap-4 sm:grid-cols-2">
        <TextField
          label={t("audience")}
          name="audience"
          value={audience}
          maxLength={200}
          placeholder={t("audiencePlaceholder")}
          onChange={(event) => setAudience(event.target.value)}
        />
        <ProviderSelect providers={providers} value={provider} onChange={setProvider} />
      </div>
      <div>
        <Button type="submit" disabled={pending}>
          <FileText aria-hidden className="size-4" />
          {pending ? t("starting") : t("submit")}
        </Button>
      </div>
    </form>
  );
}
