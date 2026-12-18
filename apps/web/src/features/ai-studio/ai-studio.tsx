"use client";

import { useState, type ReactNode } from "react";
import { RotateCcw } from "lucide-react";
import { useTranslations } from "next-intl";

import { Alert } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { TabPanel, Tabs } from "@/components/ui/tabs";
import { CaseReview } from "@/features/agents/case-review";
import { RecentRuns } from "@/features/agents/recent-runs";
import { describeRunError, type RunErrorDescription } from "@/features/agents/run-error";
import { RunErrorAlert } from "@/features/agents/run-error-alert";
import { RunProgress } from "@/features/agents/run-progress";
import { useAgentRun } from "@/features/agents/use-agent-run";
import { agentRunsApi, type AgentProvider, type AgentRun, type AgentRunSummary, type StartAgentRunRequest } from "@/lib/api";

import { DocResult } from "./doc-result";
import { DocsForm } from "./docs-form";
import { RequirementForm } from "./requirement-form";

type TabId = "cases" | "docs";

export const AI_STUDIO_TASKS = "generate-test-cases,write-test-documentation";

interface AiStudioProps {
  workspaceId: string;
  providers: readonly AgentProvider[];
  /** The agents service could not be reached or is not configured. */
  agentsUnavailable: boolean;
  projects: readonly { id: string; key: string; name: string }[];
  defaultProjectId: string | null;
  recentRuns: readonly AgentRunSummary[];
  /** The run named in the address, to show its result. */
  initialRun: AgentRun | null;
  canRun: boolean;
  canWrite: boolean;
}

/** Points the address at a run without a navigation, so a reload shows it again. */
function showRunInAddress(runId: string | null) {
  window.history.replaceState(null, "", runId ? `/ai-studio?run=${encodeURIComponent(runId)}` : "/ai-studio");
}

export function AiStudio({
  workspaceId,
  providers,
  agentsUnavailable,
  projects,
  defaultProjectId,
  recentRuns,
  initialRun,
  canRun,
  canWrite,
}: AiStudioProps) {
  const t = useTranslations("agents.aiStudio");
  const [tab, setTab] = useState<TabId>(initialRun?.task === "write-test-documentation" ? "docs" : "cases");
  const cases = useAgentRun(workspaceId, initialRun?.task === "generate-test-cases" ? initialRun : null);
  const docs = useAgentRun(workspaceId, initialRun?.task === "write-test-documentation" ? initialRun : null);
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState<RunErrorDescription | null>(null);
  const current = tab === "cases" ? cases : docs;

  async function start(request: StartAgentRunRequest, target: typeof cases) {
    setStarting(true);
    setError(null);
    try {
      const run = await target.start(request);
      showRunInAddress(run.id);
    } catch (caught) {
      setError(describeRunError(caught));
    } finally {
      setStarting(false);
    }
  }

  async function cancel(target: typeof cases) {
    try {
      await target.cancel();
    } catch (caught) {
      setError(describeRunError(caught));
    }
  }

  async function openRun(summary: AgentRunSummary) {
    setError(null);
    try {
      const run = await agentRunsApi(workspaceId).get(summary.id);
      const target = run.task === "write-test-documentation" ? docs : cases;
      target.open(run);
      setTab(run.task === "write-test-documentation" ? "docs" : "cases");
      showRunInAddress(run.id);
    } catch (caught) {
      setError(describeRunError(caught));
    }
  }

  function startOver(target: typeof cases) {
    target.reset();
    setError(null);
    showRunInAddress(null);
  }

  const refreshKey = [cases.run?.id, cases.run?.status, docs.run?.id, docs.run?.status].join(":");
  const notice = !canRun ? t("readOnly") : agentsUnavailable ? t("unavailable") : null;

  function panel(target: typeof cases, form: ReactNode, result: (run: AgentRun) => ReactNode) {
    const { run } = target;
    return (
      <div className="flex flex-col gap-6">
        {run === null ? (
          canRun ? (
            form
          ) : null
        ) : (
          <>
            <div className="flex flex-wrap items-center justify-between gap-3">
              <p className="min-w-0 truncate text-sm font-medium text-fg">{run.label}</p>
              {canRun && !target.active ? (
                <Button variant="secondary" size="sm" onClick={() => startOver(target)}>
                  <RotateCcw aria-hidden className="size-3.5" />
                  {t("startOver")}
                </Button>
              ) : null}
            </div>
            <RunProgress
              run={run}
              events={target.events}
              reconnecting={target.reconnecting}
              cancelling={target.cancelling}
              onCancel={canRun ? () => void cancel(target) : null}
            />
            {run.status === "succeeded" ? result(run) : null}
          </>
        )}
      </div>
    );
  }

  return (
    <div className="grid gap-8 xl:grid-cols-[minmax(0,1fr)_20rem]">
      <div className="flex min-w-0 flex-col gap-4">
        {notice ? <Alert tone={canRun ? "danger" : "success"}>{notice}</Alert> : null}
        <RunErrorAlert error={error} />
        <Tabs
          label={t("tabs.label")}
          idPrefix="ai-studio"
          tabs={[
            { id: "cases", label: t("tabs.cases") },
            { id: "docs", label: t("tabs.docs") },
          ]}
          selected={tab}
          onSelect={(next) => {
            setTab(next);
            setError(null);
            const run = next === "cases" ? cases.run : docs.run;
            showRunInAddress(run?.id ?? null);
          }}
        />
        <TabPanel idPrefix="ai-studio" id="cases" selected={tab === "cases"}>
          {panel(
            cases,
            <RequirementForm
              providers={providers}
              projects={projects}
              defaultProjectId={defaultProjectId}
              pending={starting}
              onSubmit={(request) => void start(request, cases)}
            />,
            (run) => (
              <CaseReview
                key={run.id}
                workspaceId={workspaceId}
                run={run}
                projects={projects}
                defaultProjectId={defaultProjectId}
                canWrite={canWrite}
              />
            ),
          )}
        </TabPanel>
        <TabPanel idPrefix="ai-studio" id="docs" selected={tab === "docs"}>
          {panel(
            docs,
            <DocsForm providers={providers} pending={starting} onSubmit={(request) => void start(request, docs)} />,
            (run) => (
              <DocResult
                key={run.id}
                run={run}
                workspaceId={workspaceId}
                defaultProjectId={defaultProjectId}
                canWrite={canWrite}
              />
            ),
          )}
        </TabPanel>
      </div>
      <aside className="xl:sticky xl:top-6 xl:self-start">
        <RecentRuns
          workspaceId={workspaceId}
          query={`task=${AI_STUDIO_TASKS}&per_page=10`}
          initial={recentRuns}
          hrefFor={(run) => `/ai-studio?run=${run.id}`}
          refreshKey={refreshKey}
          currentRunId={current.run?.id ?? null}
          onOpen={(run) => void openRun(run)}
        />
      </aside>
    </div>
  );
}
