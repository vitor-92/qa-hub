"use client";

import { useState, type FormEvent } from "react";
import { ScanSearch } from "lucide-react";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { TextField } from "@/components/ui/text-field";
import { ProviderSelect, defaultProvider } from "@/features/agents/provider-select";
import type { AgentProvider, StartAgentRunRequest } from "@/lib/api";

/** The API accepts coverage reports up to 1.5 MiB. */
export const COVERAGE_MAX_BYTES = 1_536 * 1_024;

const GITHUB_URL = /^https:\/\/github\.com\/[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+?(\.git)?\/?$/;
const GIT_REF = /^[A-Za-z0-9._/-]{1,200}$/;

export function isGithubUrl(url: string): boolean {
  return GITHUB_URL.test(url.trim());
}

export function isGitRef(ref: string): boolean {
  return GIT_REF.test(ref) && !ref.startsWith("-") && !ref.includes("..");
}

interface AuditFormProps {
  providers: readonly AgentProvider[];
  pending: boolean;
  initialUrl?: string;
  onSubmit: (request: StartAgentRunRequest) => void;
}

/** A GitHub repository to audit, with an optional coverage report from its CI. */
export function AuditForm({ providers, pending, initialUrl = "", onSubmit }: AuditFormProps) {
  const t = useTranslations("agents.repoQuality.form");
  const [url, setUrl] = useState(initialUrl);
  const [ref, setRef] = useState("");
  const [focus, setFocus] = useState("");
  const [provider, setProvider] = useState(() => defaultProvider(providers, true));
  const [coverage, setCoverage] = useState<{ name: string; text: string } | null>(null);
  const [errors, setErrors] = useState<{ url?: string; ref?: string; coverage?: string }>({});

  async function pickCoverage(file: File | undefined) {
    setErrors((current) => ({ ...current, coverage: undefined }));
    if (!file) {
      setCoverage(null);
      return;
    }
    if (file.size > COVERAGE_MAX_BYTES) {
      setCoverage(null);
      setErrors((current) => ({ ...current, coverage: t("errors.coverageSize") }));
      return;
    }
    setCoverage({ name: file.name, text: await file.text() });
  }

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const next = {
      url: isGithubUrl(url) ? undefined : t("errors.url"),
      ref: ref.trim() === "" || isGitRef(ref.trim()) ? undefined : t("errors.ref"),
      coverage: errors.coverage,
    };
    setErrors(next);
    if (next.url || next.ref || next.coverage) {
      return;
    }
    onSubmit({
      task: "audit-repository",
      provider: provider || null,
      input: {
        repository: { kind: "github", url: url.trim(), ...(ref.trim() ? { ref: ref.trim() } : {}) },
        ...(focus.trim() ? { focus: focus.trim() } : {}),
        ...(coverage?.text.trim() ? { coverageReport: coverage.text } : {}),
      },
    });
  }

  return (
    <form onSubmit={handleSubmit} noValidate className="flex flex-col gap-4" aria-label={t("label")}>
      <div className="grid gap-4 sm:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
        <TextField
          label={t("url")}
          name="repository"
          type="url"
          inputMode="url"
          value={url}
          placeholder="https://github.com/owner/repo"
          hint={t("urlHint")}
          error={errors.url}
          onChange={(event) => setUrl(event.target.value)}
        />
        <TextField
          label={t("ref")}
          name="ref"
          value={ref}
          placeholder="main"
          error={errors.ref}
          onChange={(event) => setRef(event.target.value)}
        />
      </div>
      <div className="grid gap-4 sm:grid-cols-2">
        <TextField
          label={t("focus")}
          name="focus"
          value={focus}
          maxLength={500}
          placeholder={t("focusPlaceholder")}
          onChange={(event) => setFocus(event.target.value)}
        />
        <ProviderSelect providers={providers} value={provider} onChange={setProvider} repository />
      </div>
      <div className="flex flex-col gap-1.5">
        <label htmlFor="coverage-report" className="text-sm font-medium text-fg">
          {t("coverage")}
        </label>
        <input
          id="coverage-report"
          type="file"
          accept=".info,.lcov,.xml,.json,.out,.txt"
          aria-describedby="coverage-hint"
          aria-invalid={errors.coverage ? true : undefined}
          className="text-sm text-fg-muted file:mr-3 file:rounded-lg file:border file:border-line-strong file:bg-surface-raised file:px-3 file:py-1.5 file:text-sm file:text-fg"
          onChange={(event) => void pickCoverage(event.target.files?.[0])}
        />
        <p id="coverage-hint" className={errors.coverage ? "text-xs text-danger" : "text-xs text-fg-subtle"}>
          {errors.coverage ?? (coverage ? t("coverageLoaded", { name: coverage.name }) : t("coverageHint"))}
        </p>
      </div>
      <div>
        <Button type="submit" disabled={pending}>
          <ScanSearch aria-hidden className="size-4" />
          {pending ? t("starting") : t("submit")}
        </Button>
      </div>
    </form>
  );
}
