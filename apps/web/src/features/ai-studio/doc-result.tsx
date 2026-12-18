"use client";

import { useId, useState } from "react";
import { Check, Copy, Download, Send } from "lucide-react";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { Markdown } from "@/features/agents/markdown";
import { toTestDocument } from "@/features/agents/outputs";
import type { AgentRun } from "@/lib/api";

/** A file name for the document: its title in lowercase words joined by hyphens. */
export function markdownFileName(title: string): string {
  const slug = title
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 80);
  return `${slug || "test-document"}.md`;
}

/** The generated document, rendered from Markdown, with copy and download. */
export function DocResult({ run }: { run: AgentRun }) {
  const t = useTranslations("agents.aiStudio.docs.result");
  const document = toTestDocument(run.output);
  const [copied, setCopied] = useState(false);
  const publishHint = useId();

  if (!document) {
    return <p className="text-sm text-fg-muted">{t("empty")}</p>;
  }
  const { markdown, title } = document;

  async function copy() {
    await navigator.clipboard.writeText(markdown);
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  }

  function download() {
    const url = URL.createObjectURL(new Blob([markdown], { type: "text/markdown;charset=utf-8" }));
    const link = window.document.createElement("a");
    link.href = url;
    link.download = markdownFileName(title);
    link.click();
    URL.revokeObjectURL(url);
  }

  return (
    <section aria-labelledby="doc-result" className="flex flex-col gap-4">
      <header className="flex flex-wrap items-center justify-between gap-3">
        <h2 id="doc-result" className="text-lg font-semibold text-fg">
          {t("title")}
        </h2>
        <div className="flex flex-wrap gap-2">
          <Button variant="secondary" size="sm" onClick={() => void copy()}>
            {copied ? <Check aria-hidden className="size-3.5" /> : <Copy aria-hidden className="size-3.5" />}
            {copied ? t("copied") : t("copy")}
          </Button>
          <Button variant="secondary" size="sm" onClick={download}>
            <Download aria-hidden className="size-3.5" />
            {t("download")}
          </Button>
          <span title={t("publishSoon")}>
            <Button variant="secondary" size="sm" disabled aria-describedby={publishHint}>
              <Send aria-hidden className="size-3.5" />
              {t("publish")}
            </Button>
          </span>
          <span id={publishHint} className="sr-only">
            {t("publishSoon")}
          </span>
        </div>
      </header>
      <p className="text-xs text-fg-subtle">{t("untrusted")}</p>
      <article className="rounded-xl border border-line bg-surface p-6" data-testid="doc-markdown">
        <Markdown source={markdown} />
      </article>
    </section>
  );
}
