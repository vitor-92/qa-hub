"use client";

import { useRef, useState } from "react";
import Link from "next/link";
import { ExternalLink } from "lucide-react";
import { useTranslations } from "next-intl";

import { Alert } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { SelectField } from "@/components/ui/select-field";
import { TextField } from "@/components/ui/text-field";
import { ApiError, type TestExecution } from "@/lib/api";
import { integrationsApi, type CreatedJiraBug } from "@/lib/api/integrations";

import { ActionFeedback, type Feedback } from "../settings/action-feedback";
import { failure } from "../test-cycles/feedback";

import { parseLabels } from "./jira-status";

/** What the execution page knows about Jira for this project. */
export interface JiraBugContext {
  connected: boolean;
  /** A Jira project and bug type are configured for the QA Hub project. */
  bugsReady: boolean;
  jiraProjectKey: string | null;
}

interface JiraBugActionProps {
  workspaceId: string;
  projectId: string;
  executionId: string;
  jira: JiraBugContext | null;
  /** The person may record results and the execution has an attempt with a result. */
  canFile: boolean;
  hasResult: boolean;
  onCreated: (execution: TestExecution) => void;
}

const PRIORITIES = ["Highest", "High", "Medium", "Low", "Lowest"] as const;

/** "Create Jira bug" for an execution: disabled with a reason until Jira is set up for the project. */
export function JiraBugAction({
  workspaceId,
  projectId,
  executionId,
  jira,
  canFile,
  hasResult,
  onCreated,
}: JiraBugActionProps) {
  const t = useTranslations("jira.bug");
  const tPlayer = useTranslations("testCycles.player.bug");
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<Feedback>(null);
  const [exists, setExists] = useState(false);
  const [created, setCreated] = useState<CreatedJiraBug | null>(null);
  const form = useRef<HTMLFormElement>(null);

  if (!jira?.connected || !jira.bugsReady) {
    const hint = jira?.connected ? t("configure") : tPlayer("connectJira");
    return (
      <div className="flex flex-col gap-2">
        <span title={hint} className="self-start">
          <Button size="sm" variant="secondary" disabled aria-describedby="jira-hint">
            {tPlayer("createJira")}
          </Button>
        </span>
        <p id="jira-hint" className="text-xs text-fg-subtle">
          {hint}{" "}
          <Link href="/integrations" className="text-accent hover:underline">
            {tPlayer("integrations")}
          </Link>
        </p>
      </div>
    );
  }

  if (!canFile) {
    return null;
  }

  async function create(force: boolean) {
    if (!form.current) {
      return;
    }
    const data = new FormData(form.current);
    const summary = String(data.get("summary") ?? "").trim();
    const priority = String(data.get("priority") ?? "");
    setBusy(true);
    setFeedback(null);
    try {
      const result = await integrationsApi(workspaceId).createBug(projectId, executionId, {
        summary: summary || null,
        priority: priority || null,
        labels: parseLabels(String(data.get("labels") ?? "")),
        force,
      });
      setCreated(result);
      setExists(false);
      setOpen(false);
      onCreated(result.execution);
    } catch (error) {
      if (error instanceof ApiError && error.code === "jira_bug_exists") {
        setExists(true);
      } else {
        setFeedback(failure(error));
      }
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="flex flex-col gap-2">
      <Button
        size="sm"
        variant="secondary"
        className="self-start"
        disabled={!hasResult}
        title={hasResult ? undefined : t("needsResult")}
        onClick={() => {
          setFeedback(null);
          setExists(false);
          setOpen(true);
        }}
      >
        {tPlayer("createJira")}
      </Button>
      {!hasResult ? <p className="text-xs text-fg-subtle">{t("needsResult")}</p> : null}

      {created ? (
        <div role="status" className="flex flex-col gap-1 rounded-lg border border-success bg-surface-raised px-3 py-2.5 text-sm">
          <span>
            {t.rich("created", {
              key: created.issue.key,
              link: (chunks) => (
                <a
                  href={created.issue.url}
                  target="_blank"
                  rel="noreferrer noopener"
                  title={t("open", { key: created.issue.key })}
                  className="inline-flex items-center gap-1 font-mono font-semibold text-accent hover:underline"
                >
                  {chunks}
                  <ExternalLink aria-hidden className="size-3" />
                </a>
              ),
            })}
          </span>
          <span className="text-xs text-fg-muted">{t("attachments", { count: created.attachments_uploaded })}</span>
          {created.warnings.length > 0 ? (
            <span className="text-xs text-warning">{t("warnings", { details: created.warnings.join("; ") })}</span>
          ) : null}
        </div>
      ) : null}

      <Dialog
        open={open}
        onClose={() => setOpen(false)}
        title={t("dialogTitle")}
        description={t("dialogDescription", { project: jira.jiraProjectKey ?? "Jira" })}
      >
        <form
          ref={form}
          onSubmit={(event) => {
            event.preventDefault();
            void create(false);
          }}
          className="flex flex-col gap-4"
        >
          <TextField name="summary" label={t("summary")} hint={t("summaryHint")} maxLength={255} />
          <SelectField
            name="priority"
            label={t("priority")}
            defaultValue=""
            options={[
              { value: "", label: t("priorityDefault") },
              ...PRIORITIES.map((priority) => ({ value: priority, label: priority })),
            ]}
          />
          <TextField name="labels" label={t("labels")} hint={t("labelsHint")} placeholder="checkout, regression" />
          <ActionFeedback feedback={feedback} />
          {exists ? <Alert tone="danger">{t("exists")}</Alert> : null}
          <div className="flex flex-wrap justify-end gap-2">
            <Button variant="secondary" onClick={() => setOpen(false)} disabled={busy}>
              {t("cancel")}
            </Button>
            {exists ? (
              <Button variant="danger" disabled={busy} onClick={() => void create(true)}>
                {t("createAnyway")}
              </Button>
            ) : (
              <Button type="submit" disabled={busy}>
                {busy ? t("creating") : t("create")}
              </Button>
            )}
          </div>
        </form>
      </Dialog>
    </div>
  );
}
