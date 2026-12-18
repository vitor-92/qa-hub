"use client";

import { useState, type FormEvent } from "react";
import { Sparkles } from "lucide-react";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { SelectField } from "@/components/ui/select-field";
import { TextField } from "@/components/ui/text-field";
import { TextareaField } from "@/components/ui/textarea-field";
import { ProviderSelect, defaultProvider } from "@/features/agents/provider-select";
import type { AgentProvider, StartAgentRunRequest } from "@/lib/api";

interface RequirementFormProps {
  providers: readonly AgentProvider[];
  projects: readonly { id: string; key: string; name: string }[];
  defaultProjectId: string | null;
  pending: boolean;
  onSubmit: (request: StartAgentRunRequest) => void;
}

/** Builds the requirement text the task receives from the form's parts. */
export function requirementText(story: string, criteria: string): string {
  const parts = [story.trim()];
  if (criteria.trim()) {
    parts.push(`Acceptance criteria:\n${criteria.trim()}`);
  }
  return parts.join("\n\n");
}

export function RequirementForm({ providers, projects, defaultProjectId, pending, onSubmit }: RequirementFormProps) {
  const t = useTranslations("agents.aiStudio.form");
  const tForm = useTranslations("agents.form");
  const [title, setTitle] = useState("");
  const [story, setStory] = useState("");
  const [criteria, setCriteria] = useState("");
  const [context, setContext] = useState("");
  const [projectId, setProjectId] = useState(defaultProjectId ?? "");
  const [provider, setProvider] = useState(() => defaultProvider(providers));
  const [maxCases, setMaxCases] = useState("10");
  const [language, setLanguage] = useState<"en" | "pt-BR">("en");
  const [errors, setErrors] = useState<{ title?: string; story?: string }>({});

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const requirement = requirementText(`${title.trim()}\n\n${story}`, criteria);
    const next = {
      title: title.trim() ? undefined : t("errors.title"),
      story: story.trim().length < 20 ? t("errors.story") : undefined,
    };
    setErrors(next);
    if (next.title || next.story) {
      return;
    }
    onSubmit({
      task: "generate-test-cases",
      provider: provider || null,
      project_id: projectId || null,
      label: title.trim(),
      input: {
        requirement,
        ...(context.trim() ? { context: context.trim() } : {}),
        maxCases: Number(maxCases),
        language,
      },
    });
  }

  return (
    <form onSubmit={handleSubmit} noValidate className="flex flex-col gap-4" aria-label={t("label")}>
      <TextField
        label={t("title")}
        name="title"
        value={title}
        maxLength={200}
        placeholder={t("titlePlaceholder")}
        error={errors.title}
        onChange={(event) => setTitle(event.target.value)}
      />
      <TextareaField
        label={t("story")}
        rows={5}
        value={story}
        placeholder={t("storyPlaceholder")}
        error={errors.story}
        onChange={(event) => setStory(event.target.value)}
      />
      <TextareaField
        label={t("criteria")}
        hint={t("criteriaHint")}
        rows={4}
        value={criteria}
        onChange={(event) => setCriteria(event.target.value)}
      />
      <TextareaField
        label={t("context")}
        hint={t("contextHint")}
        rows={2}
        value={context}
        onChange={(event) => setContext(event.target.value)}
      />
      <div className="grid gap-4 sm:grid-cols-2">
        <ProviderSelect providers={providers} value={provider} onChange={setProvider} />
        <SelectField
          label={t("project")}
          value={projectId}
          options={[
            { value: "", label: t("noProject") },
            ...projects.map((project) => ({ value: project.id, label: `${project.key} · ${project.name}` })),
          ]}
          onChange={(event) => setProjectId(event.target.value)}
        />
        <SelectField
          label={t("maxCases")}
          value={maxCases}
          options={["5", "10", "20", "30"].map((value) => ({ value, label: t("casesOption", { count: Number(value) }) }))}
          onChange={(event) => setMaxCases(event.target.value)}
        />
        <SelectField
          label={tForm("language")}
          value={language}
          options={[
            { value: "en", label: tForm("languages.en") },
            { value: "pt-BR", label: tForm("languages.ptBR") },
          ]}
          onChange={(event) => setLanguage(event.target.value as "en" | "pt-BR")}
        />
      </div>
      <div>
        <Button type="submit" disabled={pending}>
          <Sparkles aria-hidden className="size-4" />
          {pending ? t("starting") : t("submit")}
        </Button>
      </div>
    </form>
  );
}
