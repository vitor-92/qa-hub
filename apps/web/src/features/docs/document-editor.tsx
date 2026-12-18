"use client";

import { useMemo, useState } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { ArrowLeft, Send, Trash2 } from "lucide-react";
import { useFormatter, useTranslations } from "next-intl";

import { Alert } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { SelectField } from "@/components/ui/select-field";
import { TextField } from "@/components/ui/text-field";
import { Markdown } from "@/features/agents/markdown";
import { cn } from "@/lib/cn";
import { ApiError } from "@/lib/api";
import { DOCUMENT_KINDS, documentsApi, type DocKind, type Document } from "@/lib/api/documents";

import { ActionFeedback, type Feedback } from "../settings/action-feedback";
import { failure } from "../test-cycles/feedback";

import { publishBlocker } from "./docs";
import { SyncStatus } from "./sync-status";

type View = "write" | "split" | "preview";
const VIEWS: readonly View[] = ["write", "split", "preview"];

interface DocumentEditorProps {
  workspaceId: string;
  document: Document;
  projects: readonly { id: string; key: string; name: string }[];
  /** Atlassian is connected to the workspace. */
  connected: boolean;
  /** Projects with a Confluence space configured. */
  confluenceReadyProjects: readonly string[];
  canWrite: boolean;
  /** When the server rendered the page, for "2 hours ago". */
  renderedAt: number;
}

interface Draft {
  title: string;
  kind: DocKind;
  projectId: string;
  body: string;
}

function draftOf(document: Document): Draft {
  return {
    title: document.title,
    kind: document.kind,
    projectId: document.project?.id ?? "",
    body: document.body,
  };
}

function sameDraft(a: Draft, b: Draft): boolean {
  return a.title === b.title && a.kind === b.kind && a.projectId === b.projectId && a.body === b.body;
}

/**
 * A Markdown document: edit with a live preview, save with a version check,
 * and publish to Confluence. The preview renders through `Markdown`, which
 * drops raw HTML.
 */
export function DocumentEditor({
  workspaceId,
  document: loaded,
  projects,
  connected,
  confluenceReadyProjects,
  canWrite,
  renderedAt,
}: DocumentEditorProps) {
  const t = useTranslations("docs");
  const format = useFormatter();
  const router = useRouter();
  const api = useMemo(() => documentsApi(workspaceId), [workspaceId]);

  const [document, setDocument] = useState(loaded);
  const [draft, setDraft] = useState<Draft>(() => draftOf(loaded));
  const [view, setView] = useState<View>("split");
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<Feedback>(null);
  const [conflict, setConflict] = useState(false);
  const [remoteConflict, setRemoteConflict] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [now, setNow] = useState(renderedAt);

  // A fresher copy from the server (after router.refresh) replaces the draft.
  const [synced, setSynced] = useState(loaded);
  if (synced !== loaded) {
    setSynced(loaded);
    setDocument(loaded);
    setDraft(draftOf(loaded));
    setConflict(false);
  }

  const dirty = !sameDraft(draft, draftOf(document));
  const blocker = publishBlocker({
    connected,
    projectId: draft.projectId || null,
    confluenceReadyProjects: new Set(confluenceReadyProjects),
  });

  async function save() {
    setBusy(true);
    setFeedback(null);
    try {
      const saved = await api.update(document.id, {
        version: document.version,
        title: draft.title.trim(),
        kind: draft.kind,
        project_id: draft.projectId || null,
        body: draft.body,
      });
      setDocument(saved);
      setDraft(draftOf(saved));
      setFeedback({ tone: "success", message: t("editor.saved", { version: saved.version }) });
    } catch (error) {
      if (error instanceof ApiError && error.code === "version_conflict") {
        setConflict(true);
      } else {
        setFeedback(failure(error));
      }
    } finally {
      setBusy(false);
    }
  }

  async function publish(force: boolean) {
    setBusy(true);
    setFeedback(null);
    try {
      const published = await api.publish(document.id, force);
      setDocument(published);
      setDraft(draftOf(published));
      setRemoteConflict(false);
      setNow(Date.now());
      setFeedback({
        tone: "success",
        message: t("sync.publishedNotice", { version: published.sync.published_version ?? "–" }),
      });
    } catch (error) {
      if (error instanceof ApiError && error.code === "confluence_conflict") {
        setRemoteConflict(true);
      } else {
        setFeedback(failure(error));
      }
    } finally {
      setBusy(false);
    }
  }

  async function remove() {
    setBusy(true);
    try {
      await api.delete(document.id);
      router.push("/docs");
      router.refresh();
    } catch (error) {
      setFeedback(failure(error));
      setBusy(false);
      setConfirmDelete(false);
    }
  }

  const editable = canWrite;
  const published = document.sync.state !== "not_published";

  return (
    <div className="flex flex-col gap-5">
      <Link href="/docs" className="inline-flex items-center gap-1.5 self-start text-sm text-fg-muted hover:text-fg">
        <ArrowLeft aria-hidden className="size-4" />
        {t("editor.back")}
      </Link>

      <header className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center gap-2">
          <Badge tone="neutral">{t(`kinds.${document.kind}`)}</Badge>
          {document.project ? <Badge tone="muted">{document.project.key}</Badge> : null}
          {document.source !== "manual" ? <Badge tone="accent">{t(`sources.${document.source}`)}</Badge> : null}
          <span className="text-xs text-fg-subtle">
            {t("editor.meta", {
              version: document.version,
              when: format.dateTime(new Date(document.updated_at), { dateStyle: "medium", timeStyle: "short" }),
              name: document.updated_by?.name ?? t("editor.someone"),
            })}
          </span>
        </div>
        <h1 className="text-2xl font-semibold tracking-tight text-fg sm:text-3xl">{document.title}</h1>
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-line bg-surface px-4 py-3 text-sm">
          <SyncStatus sync={document.sync} now={now} />
          {editable ? (
            <Button
              size="sm"
              variant={published ? "secondary" : "primary"}
              disabled={busy || dirty || blocker !== null}
              title={dirty ? t("editor.saveBeforePublish") : blocker ? t(`sync.${blocker}`) : undefined}
              onClick={() => void publish(false)}
            >
              <Send aria-hidden className="size-3.5" />
              {busy
                ? t("sync.publishing")
                : document.sync.state === "outdated"
                  ? t("sync.republish")
                  : published
                    ? t("sync.publishAgain")
                    : t("sync.publish")}
            </Button>
          ) : null}
        </div>
        {document.sync.last_error ? (
          <Alert tone="danger">{t("sync.lastError", { error: document.sync.last_error })}</Alert>
        ) : null}
        {editable && blocker ? (
          <p className="text-xs text-fg-subtle">
            {t(`sync.${blocker}`)}{" "}
            {blocker !== "needsProject" ? (
              <Link href="/integrations" className="text-accent hover:underline">
                {t("sync.integrationsLink")}
              </Link>
            ) : null}
          </p>
        ) : null}
      </header>

      {remoteConflict ? (
        <div className="flex flex-col gap-2 rounded-lg border border-warning bg-warning/10 p-3 text-sm text-fg">
          <p role="alert">{t("sync.conflict")}</p>
          <Button size="sm" variant="danger" className="self-start" disabled={busy} onClick={() => void publish(true)}>
            {t("sync.overwrite")}
          </Button>
        </div>
      ) : null}
      {conflict ? (
        <div className="flex flex-wrap items-center gap-3 rounded-lg border border-danger bg-danger-soft p-3 text-sm text-fg">
          <p role="alert" className="flex-1">
            {t("editor.conflict")}
          </p>
          <Button size="sm" variant="secondary" onClick={() => router.refresh()}>
            {t("editor.reload")}
          </Button>
        </div>
      ) : null}
      <ActionFeedback feedback={feedback} />
      {!editable ? <p className="text-sm text-fg-muted">{t("editor.readOnly")}</p> : null}

      {editable ? (
        <div className="grid gap-4 sm:grid-cols-[minmax(0,2fr)_minmax(0,1fr)_minmax(0,1fr)]">
          <TextField
            name="title"
            label={t("titleField")}
            value={draft.title}
            maxLength={200}
            required
            onChange={(event) => setDraft({ ...draft, title: event.target.value })}
          />
          <SelectField
            name="kind"
            label={t("kindField")}
            value={draft.kind}
            onChange={(event) => setDraft({ ...draft, kind: event.target.value as DocKind })}
            options={DOCUMENT_KINDS.map((kind) => ({ value: kind, label: t(`kinds.${kind}`) }))}
          />
          <SelectField
            name="project"
            label={t("projectField")}
            value={draft.projectId}
            onChange={(event) => setDraft({ ...draft, projectId: event.target.value })}
            options={[
              { value: "", label: t("noProject") },
              ...projects.map((project) => ({ value: project.id, label: `${project.key} – ${project.name}` })),
            ]}
          />
        </div>
      ) : null}

      {editable ? (
        <div role="radiogroup" aria-label={t("editor.viewLabel")} className="flex gap-1 self-start rounded-lg border border-line p-1">
          {VIEWS.map((option) => (
            <button
              key={option}
              type="button"
              role="radio"
              aria-checked={view === option}
              onClick={() => setView(option)}
              className={cn(
                "rounded-md px-3 py-1 text-xs font-medium",
                view === option ? "bg-surface-raised text-fg" : "text-fg-muted hover:text-fg",
              )}
            >
              {t(option === "write" ? "editor.write" : option === "split" ? "editor.split" : "editor.preview")}
            </button>
          ))}
        </div>
      ) : null}

      <div className={cn("grid gap-4", editable && view === "split" && "lg:grid-cols-2")}>
        {editable && view !== "preview" ? (
          <div className="flex flex-col gap-1.5">
            <label htmlFor="document-body" className="text-sm font-medium text-fg">
              {t("editor.body")}
            </label>
            <textarea
              id="document-body"
              value={draft.body}
              maxLength={200000}
              spellCheck
              aria-describedby="document-body-hint"
              onChange={(event) => setDraft({ ...draft, body: event.target.value })}
              className="min-h-[32rem] w-full resize-y rounded-lg border border-line-strong bg-canvas px-3 py-2.5 font-mono text-sm leading-relaxed text-fg"
            />
            <p id="document-body-hint" className="text-xs text-fg-subtle">
              {t("editor.markdownHint")}
            </p>
          </div>
        ) : null}
        {!editable || view !== "write" ? (
          <section aria-label={t("editor.preview")} className="flex flex-col gap-1.5">
            {editable ? <h2 className="text-sm font-medium text-fg">{t("editor.preview")}</h2> : null}
            <article
              data-testid="document-preview"
              className="min-h-[32rem] overflow-x-auto rounded-xl border border-line bg-surface p-6"
            >
              {draft.body.trim() ? (
                <Markdown source={draft.body} />
              ) : (
                <p className="text-sm text-fg-subtle">{t("editor.previewEmpty")}</p>
              )}
            </article>
          </section>
        ) : null}
      </div>

      {editable ? (
        <div className="sticky bottom-0 -mx-1 flex flex-wrap items-center justify-end gap-3 border-t border-line bg-canvas/95 px-1 py-4">
          <Button variant="ghost" className="mr-auto" disabled={busy} onClick={() => setConfirmDelete(true)}>
            <Trash2 aria-hidden className="size-4" />
            {t("editor.delete")}
          </Button>
          <p className="text-sm text-fg-muted" role="status">
            {dirty ? t("editor.unsaved") : ""}
          </p>
          <Button variant="secondary" disabled={!dirty || busy} onClick={() => setDraft(draftOf(document))}>
            {t("editor.discard")}
          </Button>
          <Button disabled={!dirty || busy || !draft.title.trim()} onClick={() => void save()}>
            {busy ? t("editor.saving") : t("editor.save")}
          </Button>
        </div>
      ) : null}

      <Dialog
        open={confirmDelete}
        onClose={() => setConfirmDelete(false)}
        title={t("editor.deleteTitle")}
        description={t("editor.deleteBody")}
      >
        <div className="flex justify-end gap-2">
          <Button variant="secondary" onClick={() => setConfirmDelete(false)} disabled={busy}>
            {t("cancel")}
          </Button>
          <Button variant="danger" onClick={() => void remove()} disabled={busy}>
            {t("editor.delete")}
          </Button>
        </div>
      </Dialog>
    </div>
  );
}
