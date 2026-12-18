"use client";

import { useEffect, useMemo, useState } from "react";
import Link from "next/link";
import { Search, Upload } from "lucide-react";
import { useTranslations } from "next-intl";

import { Alert } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { ApiError, type TestCase } from "@/lib/api";
import { integrationsApi, type JiraIssueStatus } from "@/lib/api/integrations";

import { ActionFeedback, type Feedback } from "../settings/action-feedback";
import { failure } from "../test-cycles/feedback";

import { JiraChip } from "./jira-chip";
import { jiraKeysOf } from "./jira-status";
import { useIssueStatuses } from "./use-issue-statuses";

/** What the case page knows about Jira for this project. */
export interface CaseJiraContext {
  connected: boolean;
  /** A Jira project and test case issue type are configured. */
  testsReady: boolean;
  statuses: JiraIssueStatus[];
}

interface CaseJiraPanelProps {
  workspaceId: string;
  projectId: string;
  testCase: TestCase;
  jira: CaseJiraContext | null;
  canWrite: boolean;
  /** Unsaved edits: linking saves a new version, so it waits until they are saved or discarded. */
  dirty: boolean;
  onUpdated: (testCase: TestCase, message: string) => void;
}

const SEARCH_DELAY_MS = 300;

/** Jira on a test case: linked issues with their status, a picker to link one, and push to Jira. */
export function CaseJiraPanel({ workspaceId, projectId, testCase, jira, canWrite, dirty, onUpdated }: CaseJiraPanelProps) {
  const t = useTranslations("jira.case");
  const api = useMemo(() => integrationsApi(workspaceId), [workspaceId]);
  const keys = jiraKeysOf(testCase.links);
  const connected = Boolean(jira?.connected);
  const statuses = useIssueStatuses(workspaceId, jira?.statuses, keys, connected);

  const [query, setQuery] = useState("");
  const [results, setResults] = useState<JiraIssueStatus[] | null>(null);
  const [searching, setSearching] = useState(false);
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<Feedback>(null);
  const [pushExists, setPushExists] = useState(false);

  const term = query.trim();
  useEffect(() => {
    if (!connected || !canWrite || term.length < 2) {
      return;
    }
    const controller = new AbortController();
    const timer = window.setTimeout(() => {
      setSearching(true);
      api
        .searchIssues(term, projectId, controller.signal)
        .then((found) => setResults(found))
        .catch((error: unknown) => {
          if (!controller.signal.aborted) {
            setFeedback(failure(error));
          }
        })
        .finally(() => {
          if (!controller.signal.aborted) {
            setSearching(false);
          }
        });
    }, SEARCH_DELAY_MS);
    return () => {
      controller.abort();
      window.clearTimeout(timer);
    };
  }, [api, canWrite, connected, projectId, term]);

  async function link(key: string) {
    setBusy(true);
    setFeedback(null);
    try {
      const updated = await api.linkCaseIssue(projectId, testCase.id, key, testCase.version);
      setQuery("");
      setResults(null);
      onUpdated(
        updated,
        updated.version > testCase.version
          ? t("linkedNotice", { key, version: updated.version })
          : t("alreadyLinked", { key }),
      );
    } catch (error) {
      setFeedback(failure(error));
    } finally {
      setBusy(false);
    }
  }

  async function push(force: boolean) {
    setBusy(true);
    setFeedback(null);
    try {
      const pushed = await api.pushCase(projectId, testCase.id, force);
      setPushExists(false);
      onUpdated(pushed.case, t("pushed", { key: pushed.issue.key, version: pushed.case.version }));
    } catch (error) {
      if (error instanceof ApiError && error.code === "jira_issue_exists") {
        setPushExists(true);
      } else {
        setFeedback(failure(error));
      }
    } finally {
      setBusy(false);
    }
  }

  const blockedByDraft = dirty ? t("saveFirst") : undefined;
  const linked = new Set(keys);

  return (
    <section aria-labelledby="case-jira-title" className="mt-4 rounded-xl border border-line bg-surface p-4 sm:p-5">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h2 id="case-jira-title" className="text-sm font-semibold text-fg">
            {t("title")}
          </h2>
          {keys.length > 0 ? (
            <ul aria-label={t("linked")} className="mt-2 flex flex-wrap gap-1.5">
              {keys.map((key) => (
                <li key={key}>
                  <JiraChip issueKey={key} status={statuses.get(key)} />
                </li>
              ))}
            </ul>
          ) : (
            <p className="mt-1 text-sm text-fg-subtle">{t("noLinks")}</p>
          )}
        </div>
        {connected && canWrite && jira?.testsReady ? (
          <div className="flex flex-col items-end gap-1">
            <Button
              size="sm"
              variant="secondary"
              disabled={busy || dirty}
              title={blockedByDraft ?? t("pushHint")}
              onClick={() => void push(false)}
            >
              <Upload aria-hidden className="size-3.5" />
              {busy ? t("pushing") : t("push")}
            </Button>
          </div>
        ) : null}
      </div>

      {!connected || (canWrite && !jira?.testsReady) ? (
        <p className="mt-3 text-xs text-fg-subtle">
          {connected ? t("configure") : t("connect")}{" "}
          <Link href="/integrations" className="text-accent hover:underline">
            {t("integrationsLink")}
          </Link>
        </p>
      ) : null}

      {pushExists ? (
        <div className="mt-3 flex flex-wrap items-center gap-2">
          <Alert tone="danger" className="flex-1">
            {t("pushExists")}
          </Alert>
          <Button size="sm" variant="danger" disabled={busy} onClick={() => void push(true)}>
            {t("pushAnyway")}
          </Button>
        </div>
      ) : null}

      {connected && canWrite ? (
        <div className="mt-4 flex flex-col gap-2">
          <label htmlFor="jira-search" className="text-sm font-medium text-fg">
            {t("search")}
          </label>
          <div className="relative">
            <Search aria-hidden className="pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2 text-fg-subtle" />
            <input
              id="jira-search"
              type="search"
              value={query}
              disabled={dirty}
              title={blockedByDraft}
              aria-describedby="jira-search-hint"
              onChange={(event) => {
                setQuery(event.target.value);
                if (event.target.value.trim().length < 2) {
                  setResults(null);
                }
              }}
              className="w-full rounded-lg border border-line-strong bg-canvas py-2 pl-9 pr-3 text-sm text-fg placeholder:text-fg-subtle disabled:opacity-60"
              placeholder="PAY-123"
            />
          </div>
          <p id="jira-search-hint" className="text-xs text-fg-subtle">
            {blockedByDraft ?? t("searchHint")}
          </p>
          <div aria-live="polite">
            {searching ? <p className="text-sm text-fg-muted">{t("searching")}</p> : null}
            {!searching && results && term.length >= 2 ? (
              results.length === 0 ? (
                <p className="text-sm text-fg-subtle">{t("noResults")}</p>
              ) : (
                <ul className="flex flex-col divide-y divide-line rounded-lg border border-line">
                  {results.map((issue) => (
                    <li key={issue.key} className="flex items-center gap-3 px-3 py-2 text-sm">
                      <JiraChip issueKey={issue.key} status={issue} />
                      <span className="min-w-0 flex-1 truncate text-fg">{issue.summary}</span>
                      <Button
                        size="sm"
                        variant="secondary"
                        disabled={busy || linked.has(issue.key)}
                        onClick={() => void link(issue.key)}
                        aria-label={`${t("link")} ${issue.key}`}
                      >
                        {t("link")}
                      </Button>
                    </li>
                  ))}
                </ul>
              )
            ) : null}
          </div>
        </div>
      ) : null}

      <ActionFeedback feedback={feedback} className="mt-3" />
    </section>
  );
}
