"use client";

import { useId, useState } from "react";
import { useRouter } from "next/navigation";
import { Check, Copy, Download, FileText } from "lucide-react";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { Markdown } from "@/features/agents/markdown";
import { toTestDocument } from "@/features/agents/outputs";
import { documentHref } from "@/features/docs/docs";
import { ActionFeedback, type Feedback } from "@/features/settings/action-feedback";
import { failure } from "@/features/test-cycles/feedback";
import type { AgentRun } from "@/lib/api";
import { DOCUMENT_KINDS, createDocumentFromMarkdown, type DocKind } from "@/lib/api/documents";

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

/** The kind the run was asked to write, as a Docs kind. */
export function runDocumentKind(input: unknown): DocKind {
  const kind = typeof input === "object" && input !== null ? (input as { kind?: unknown }).kind : undefined;
  return typeof kind === "string" && (DOCUMENT_KINDS as readonly string[]).includes(kind) ? (kind as DocKind) : "other";
}

interface DocResultProps {
  run: AgentRun;
  workspaceId: string;
  /** The project new documents belong to when the run names none. */
  defaultProjectId: string | null;
  canWrite: boolean;
}

/**
 * The generated document, rendered from Markdown, with copy, download and
 * "Save to Docs", which stores it as a document and opens it in the editor,
 * where it can be reviewed and published to Confluence.
 */
export function DocResult({ run, workspaceId, defaultProjectId, canWrite }: DocResultProps) {
  const t = useTranslations("agents.aiStudio.docs.result");
  const router = useRouter();
  const document = toTestDocument(run.output);
  const [copied, setCopied] = useState(false);
  const [saving, setSaving] = useState(false);
  const [feedback, setFeedback] = useState<Feedback>(null);
  const saveHint = useId();

  if (!document) {
    return <p className="text-sm text-fg-muted">{t("empty")}</p>;
  }
  const { markdown, title } = document;

  async function copy() {
    await navigator.clipboard.writeText(markdown);
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  }

  async function save() {
    setSaving(true);
    setFeedback(null);
    try {
      const saved = await createDocumentFromMarkdown(workspaceId, {
        markdown,
        title: title || null,
        kind: runDocumentKind(run.input),
        project_id: run.project_id ?? defaultProjectId,
        source_run_id: run.id,
      });
      router.push(documentHref(saved.id));
    } catch (error) {
      setFeedback(failure(error));
      setSaving(false);
    }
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
          {canWrite ? (
            <Button size="sm" disabled={saving} aria-describedby={saveHint} onClick={() => void save()}>
              <FileText aria-hidden className="size-3.5" />
              {saving ? t("saving") : t("save")}
            </Button>
          ) : null}
        </div>
      </header>
      <ActionFeedback feedback={feedback} />
      <p className="text-xs text-fg-subtle">
        {t("untrusted")} {canWrite ? <span id={saveHint}>{t("saveHint")}</span> : null}
      </p>
      <article className="rounded-xl border border-line bg-surface p-6" data-testid="doc-markdown">
        <Markdown source={markdown} />
      </article>
    </section>
  );
}
