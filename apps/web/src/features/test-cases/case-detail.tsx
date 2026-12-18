"use client";

import { useMemo, useState, useTransition } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { Archive, ArchiveRestore, ChevronRight, Copy } from "lucide-react";
import { useTranslations } from "next-intl";

import { Alert } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { AiBadge } from "@/features/agents/ai-badge";
import { Button } from "@/components/ui/button";
import { TabPanel, Tabs } from "@/components/ui/tabs";
import { testLibraryApi, type TestCase, type TestFolder } from "@/lib/api";

import { CaseJiraPanel, type CaseJiraContext } from "../integrations/case-jira-panel";
import { describeActionError, type ActionErrorDescription } from "../settings/action-error";
import { ActionFeedback } from "../settings/action-feedback";

import { PriorityBadge, StatusBadge } from "./badges";
import { DetailsEditor, LinksEditor, StepsEditor } from "./case-editor";
import { casePath } from "./case-key";
import { createKeyFactory, draftFromCase, draftToFields, isDirty, type CaseDraft } from "./draft";
import { folderPath } from "./folder-tree";
import { HistoryPanel, type VersionRow } from "./history-panel";
import { SaveFailure } from "./save-failure";
import { useCaseSave, type CaseTab } from "./use-case-save";

type Tab = CaseTab | "history";

interface CaseDetailProps {
  workspaceId: string;
  projectId: string;
  testCase: TestCase;
  folders: TestFolder[];
  members: { id: string; name: string }[];
  versions: VersionRow[];
  /** Last change, already formatted for the user's locale. */
  updatedLabel: string;
  canWrite: boolean;
  /** Jira for this project, or null when integrations are off or unreachable. */
  jira?: CaseJiraContext | null;
}

/** A test case with its details, steps, links and history, editable by people who may write tests. */
export function CaseDetail({
  workspaceId,
  projectId,
  testCase,
  folders,
  members,
  versions,
  updatedLabel,
  canWrite,
  jira = null,
}: CaseDetailProps) {
  const t = useTranslations("testCases.detail");
  const router = useRouter();
  const api = useMemo(() => testLibraryApi(workspaceId, projectId), [workspaceId, projectId]);
  const newKey = useMemo(() => createKeyFactory("edit"), []);
  const memberNames = useMemo(() => new Map(members.map((member) => [member.id, member.name])), [members]);

  const [current, setCurrent] = useState(testCase);
  const [draft, setDraft] = useState<CaseDraft>(() => draftFromCase(testCase, newKey));
  const [tab, setTab] = useState<Tab>("details");
  const [notice, setNotice] = useState<string | null>(null);
  const [actionError, setActionError] = useState<ActionErrorDescription | null>(null);
  const [discardOnSync, setDiscardOnSync] = useState(false);
  const [acting, startAction] = useTransition();
  const save = useCaseSave();

  const saved = useMemo(() => draftFromCase(current, newKey), [current, newKey]);
  const dirty = isDirty(draft, saved);
  const editable = canWrite && current.archived_at == null;

  // The server sent a fresher copy (after router.refresh): adopt it, keeping unsaved edits unless asked to drop them.
  const [synced, setSynced] = useState(testCase);
  if (synced !== testCase) {
    setSynced(testCase);
    if (
      testCase.version > current.version ||
      (testCase.version === current.version && testCase.updated_at !== current.updated_at)
    ) {
      setCurrent(testCase);
      if (discardOnSync || !isDirty(draft, draftFromCase(current, newKey))) {
        setDraft(draftFromCase(testCase, newKey));
        setDiscardOnSync(false);
      }
    }
  }

  function adopt(next: TestCase, message: string) {
    setCurrent(next);
    setDraft(draftFromCase(next, newKey));
    setNotice(message);
    save.clear();
    router.refresh();
  }

  function handleSave() {
    setNotice(null);
    save.submit(
      draft,
      async () => {
        const before = current.version;
        const updated = await api.updateCase(current.id, { ...draftToFields(draft), version: current.version });
        adopt(
          updated,
          updated.version > before ? t("savedVersion", { version: updated.version }) : t("savedNoVersion"),
        );
      },
      (target) => setTab(target),
    );
  }

  function reload() {
    setDiscardOnSync(true);
    save.clear();
    router.refresh();
  }

  function act(action: () => Promise<void>) {
    setNotice(null);
    setActionError(null);
    startAction(async () => {
      try {
        await action();
      } catch (cause) {
        setActionError(describeActionError(cause));
      }
    });
  }

  const path = folderPath(folders, current.folder_id);
  const editorProps = { draft, onChange: setDraft, readOnly: !editable, errors: save.errors };

  return (
    <div className="flex flex-col gap-6">
      <nav aria-label={t("breadcrumb")}>
        <ol className="flex flex-wrap items-center gap-1 text-sm text-fg-muted">
          <li>
            <Link href="/tests/cases" className="hover:text-fg">
              {t("library")}
            </Link>
          </li>
          {path.map((name, index) => (
            <li key={`${name}-${index}`} className="flex items-center gap-1">
              <ChevronRight aria-hidden className="size-3.5 text-fg-subtle" />
              {name}
            </li>
          ))}
        </ol>
      </nav>

      <header className="flex flex-wrap items-start justify-between gap-4">
        <div className="min-w-0">
          <p className="font-mono text-sm font-semibold text-accent">{current.key}</p>
          <h1 className="mt-1 text-2xl font-semibold tracking-tight text-fg sm:text-3xl">{current.title}</h1>
          <div className="mt-3 flex flex-wrap items-center gap-2">
            <StatusBadge status={current.status} />
            <PriorityBadge priority={current.priority} />
            <AiBadge source={current.source} />
            {current.archived_at ? <Badge tone="muted">{t("archived")}</Badge> : null}
            <span className="text-xs text-fg-subtle">
              {t("meta", {
                version: current.version,
                date: updatedLabel,
                author: current.updated_by?.name ?? t("someone"),
              })}
            </span>
          </div>
        </div>
        {canWrite ? (
          <div className="flex flex-wrap gap-2">
            <Button
              variant="secondary"
              disabled={acting}
              onClick={() =>
                act(async () => {
                  const copy = await api.duplicateCase(current.id);
                  router.push(casePath(copy.key));
                })
              }
            >
              <Copy aria-hidden className="size-4" />
              {t("duplicate")}
            </Button>
            {current.archived_at ? (
              <Button
                variant="secondary"
                disabled={acting}
                onClick={() => act(async () => adopt(await api.restoreCase(current.id), t("restored")))}
              >
                <ArchiveRestore aria-hidden className="size-4" />
                {t("restore")}
              </Button>
            ) : (
              <Button
                variant="danger"
                disabled={acting || dirty}
                title={dirty ? t("saveFirst") : undefined}
                onClick={() => act(async () => adopt(await api.archiveCase(current.id), t("archivedNotice")))}
              >
                <Archive aria-hidden className="size-4" />
                {t("archive")}
              </Button>
            )}
          </div>
        ) : null}
      </header>

      {current.archived_at && canWrite ? <Alert tone="success">{t("archivedReadOnly")}</Alert> : null}
      {notice ? <Alert tone="success">{notice}</Alert> : null}
      <ActionFeedback feedback={actionError ? { tone: "danger", error: actionError } : null} />
      <SaveFailure failure={save.failure} onReload={reload} />

      <div>
        <Tabs<Tab>
          label={t("tabsLabel")}
          idPrefix="case"
          selected={tab}
          onSelect={setTab}
          tabs={[
            { id: "details", label: t("tabs.details") },
            { id: "steps", label: t("tabs.steps"), suffix: draft.steps.length },
            { id: "links", label: t("tabs.links"), suffix: draft.links.length },
            { id: "history", label: t("tabs.history"), suffix: versions.length },
          ]}
        />
        <TabPanel idPrefix="case" id="details" selected={tab === "details"}>
          <DetailsEditor {...editorProps} folders={folders} members={members} />
        </TabPanel>
        <TabPanel idPrefix="case" id="steps" selected={tab === "steps"}>
          <StepsEditor {...editorProps} newKey={newKey} />
        </TabPanel>
        <TabPanel idPrefix="case" id="links" selected={tab === "links"}>
          <LinksEditor {...editorProps} newKey={newKey} />
          <CaseJiraPanel
            workspaceId={workspaceId}
            projectId={projectId}
            testCase={current}
            jira={jira}
            canWrite={editable}
            dirty={dirty}
            onUpdated={adopt}
          />
        </TabPanel>
        <TabPanel idPrefix="case" id="history" selected={tab === "history"}>
          <HistoryPanel
            api={api}
            caseId={current.id}
            versions={versions}
            currentVersion={current.version}
            active={tab === "history"}
            canRestore={editable}
            memberNames={memberNames}
            onRestored={(restored) => adopt(restored, t("restoredVersion", { version: restored.version }))}
          />
        </TabPanel>
      </div>

      {editable && tab !== "history" ? (
        <div className="sticky bottom-0 -mx-1 flex flex-wrap items-center justify-end gap-3 border-t border-line bg-canvas/95 px-1 py-4">
          <p className="mr-auto text-sm text-fg-muted" role="status">
            {dirty ? t("unsaved") : ""}
          </p>
          <Button
            variant="secondary"
            disabled={!dirty || save.pending}
            onClick={() => setDraft(draftFromCase(current, newKey))}
          >
            {t("discard")}
          </Button>
          <Button disabled={!dirty || save.pending} onClick={handleSave}>
            {save.pending ? t("saving") : t("save")}
          </Button>
        </div>
      ) : null}
    </div>
  );
}
