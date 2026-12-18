"use client";

import { useEffect, useState, type ReactNode } from "react";
import { ListChecks, ListTodo, RotateCcw } from "lucide-react";
import { useLocale, useTranslations } from "next-intl";

import { Alert } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { CaseReview } from "@/features/agents/case-review";
import { toRepoAudit, toStaticAnalysis, toTestPlan } from "@/features/agents/outputs";
import { RecentRuns } from "@/features/agents/recent-runs";
import { describeRunError, type RunErrorDescription } from "@/features/agents/run-error";
import { RunErrorAlert } from "@/features/agents/run-error-alert";
import { RunProgress } from "@/features/agents/run-progress";
import { useAgentRun } from "@/features/agents/use-agent-run";
import { agentRunsApi, type AgentProvider, type AgentRun, type AgentRunSummary, type StartAgentRunRequest } from "@/lib/api";

import { AiAssessment } from "./ai-assessment";
import { AuditForm } from "./audit-form";
import { MeasuredFacts } from "./measured-facts";
import { PlanView } from "./plan-view";
import { ScoreTrend } from "./score-trend";

export const AUDIT_HISTORY_QUERY = "task=audit-repository&per_page=10";

interface RepoQualityProps {
  workspaceId: string;
  providers: readonly AgentProvider[];
  agentsUnavailable: boolean;
  projects: readonly { id: string; key: string; name: string }[];
  defaultProjectId: string | null;
  history: readonly AgentRunSummary[];
  initialRun: AgentRun | null;
  canRun: boolean;
  canWrite: boolean;
}

function showRunInAddress(runId: string | null) {
  window.history.replaceState(null, "", runId ? `/repo-quality?run=${encodeURIComponent(runId)}` : "/repo-quality");
}

/** The repository an audit read, as the follow-up tasks take it. */
export function repositoryOf(run: AgentRun): Record<string, unknown> | null {
  const input = run.input as Record<string, unknown>;
  const repository = input.repository;
  return typeof repository === "object" && repository !== null && !Array.isArray(repository)
    ? (repository as Record<string, unknown>)
    : null;
}

export function RepoQuality({
  workspaceId,
  providers,
  agentsUnavailable,
  projects,
  defaultProjectId,
  history,
  initialRun,
  canRun,
  canWrite,
}: RepoQualityProps) {
  const t = useTranslations("agents.repoQuality");
  const locale = useLocale();
  const audit = useAgentRun(workspaceId, initialRun);
  const plan = useAgentRun(workspaceId);
  const design = useAgentRun(workspaceId);
  const [starting, setStarting] = useState<"audit" | "plan" | "design" | null>(null);
  const [error, setError] = useState<RunErrorDescription | null>(null);
  const [trend, setTrend] = useState<AgentRunSummary[]>([]);

  const run = audit.run;
  const repositoryUrl = run?.repository_url ?? null;
  const auditDone = run?.status === "succeeded";

  // The score trend of the shown repository, reloaded when an audit of it ends.
  useEffect(() => {
    if (repositoryUrl === null || !auditDone) {
      return;
    }
    let current = true;
    agentRunsApi(workspaceId)
      .list(`task=audit-repository&status=succeeded&per_page=50&repository=${encodeURIComponent(repositoryUrl)}`)
      .then((page) => {
        if (current) {
          setTrend(page.items);
        }
      })
      .catch(() => {});
    return () => {
      current = false;
    };
  }, [workspaceId, repositoryUrl, auditDone]);

  async function start(kind: "audit" | "plan" | "design", request: StartAgentRunRequest) {
    const target = kind === "audit" ? audit : kind === "plan" ? plan : design;
    setStarting(kind);
    setError(null);
    try {
      const started = await target.start(request);
      if (kind === "audit") {
        showRunInAddress(started.id);
      }
    } catch (caught) {
      setError(describeRunError(caught));
    } finally {
      setStarting(null);
    }
  }

  async function cancel(target: typeof audit) {
    try {
      await target.cancel();
    } catch (caught) {
      setError(describeRunError(caught));
    }
  }

  async function openAudit(summary: AgentRunSummary) {
    setError(null);
    try {
      const opened = await agentRunsApi(workspaceId).get(summary.id);
      audit.open(opened);
      plan.reset();
      design.reset();
      setTrend([]);
      showRunInAddress(opened.id);
    } catch (caught) {
      setError(describeRunError(caught));
    }
  }

  function startOver() {
    audit.reset();
    plan.reset();
    design.reset();
    setError(null);
    setTrend([]);
    showRunInAddress(null);
  }

  function followUp(target: typeof audit, testId: string, title: string, result: (finished: AgentRun) => ReactNode) {
    if (target.run === null) {
      return null;
    }
    return (
      <section aria-label={title} data-testid={testId} className="flex flex-col gap-4 rounded-xl border border-line bg-surface p-5 sm:p-6">
        <h2 className="text-base font-semibold text-fg">{title}</h2>
        <RunProgress
          run={target.run}
          events={target.events}
          reconnecting={target.reconnecting}
          cancelling={target.cancelling}
          onCancel={canRun ? () => void cancel(target) : null}
        />
        {target.run.status === "succeeded" ? result(target.run) : null}
      </section>
    );
  }

  const repository = run ? repositoryOf(run) : null;
  const report = run && auditDone ? toRepoAudit(run.output) : null;
  const notice = !canRun ? t("readOnly") : agentsUnavailable ? t("unavailable") : null;
  const refreshKey = [run?.id, run?.status].join(":");

  return (
    <div className="grid gap-8 xl:grid-cols-[minmax(0,1fr)_20rem]">
      <div className="flex min-w-0 flex-col gap-6">
        {notice ? <Alert tone={canRun ? "danger" : "success"}>{notice}</Alert> : null}
        <RunErrorAlert error={error} />

        {run === null ? (
          canRun ? (
            <section className="rounded-xl border border-line bg-surface p-5 sm:p-6">
              <AuditForm
                providers={providers}
                pending={starting === "audit"}
                onSubmit={(request) => void start("audit", request)}
              />
            </section>
          ) : null
        ) : (
          <>
            <div className="flex flex-wrap items-center justify-between gap-3">
              <p className="min-w-0 truncate text-sm font-medium text-fg">{run.label}</p>
              {canRun && !audit.active ? (
                <Button variant="secondary" size="sm" onClick={startOver}>
                  <RotateCcw aria-hidden className="size-3.5" />
                  {t("startOver")}
                </Button>
              ) : null}
            </div>
            <RunProgress
              run={run}
              events={audit.events}
              reconnecting={audit.reconnecting}
              cancelling={audit.cancelling}
              onCancel={canRun ? () => void cancel(audit) : null}
            />
            {auditDone ? (
              <>
                <MeasuredFacts analysis={toStaticAnalysis(run.static_analysis)} />
                {report ? <AiAssessment audit={report} /> : <Alert tone="danger">{t("unreadable")}</Alert>}
                {canRun && report && repository ? (
                  <section aria-labelledby="next-steps" className="rounded-xl border border-line bg-surface p-5 sm:p-6">
                    <h2 id="next-steps" className="text-base font-semibold text-fg">
                      {t("next.title")}
                    </h2>
                    <p className="mt-1 text-sm text-fg-muted">{t("next.description")}</p>
                    <div className="mt-4 flex flex-wrap gap-3">
                      <Button
                        variant="secondary"
                        disabled={starting !== null || plan.active}
                        onClick={() =>
                          void start("plan", {
                            task: "plan-test-gaps",
                            provider: run.provider,
                            project_id: run.project_id ?? null,
                            input: { repository, audit: run.output },
                          })
                        }
                      >
                        <ListTodo aria-hidden className="size-4" />
                        {starting === "plan" ? t("next.starting") : t("next.plan")}
                      </Button>
                      <Button
                        variant="secondary"
                        disabled={starting !== null || design.active}
                        onClick={() =>
                          void start("design", {
                            task: "design-tests-from-repository",
                            provider: run.provider,
                            project_id: run.project_id ?? null,
                            input: { repository, maxCases: 10, language: locale === "pt-BR" ? "pt-BR" : "en" },
                          })
                        }
                      >
                        <ListChecks aria-hidden className="size-4" />
                        {starting === "design" ? t("next.starting") : t("next.design")}
                      </Button>
                    </div>
                  </section>
                ) : null}
                {followUp(plan, "plan-run", t("plan.title"), (finished) => {
                  const parsed = toTestPlan(finished.output);
                  return parsed ? <PlanView plan={parsed} /> : <Alert tone="danger">{t("unreadable")}</Alert>;
                })}
                {followUp(design, "design-run", t("design.title"), (finished) => (
                  <CaseReview
                    key={finished.id}
                    workspaceId={workspaceId}
                    run={finished}
                    projects={projects}
                    defaultProjectId={defaultProjectId}
                    canWrite={canWrite}
                  />
                ))}
              </>
            ) : null}
          </>
        )}
      </div>
      <aside className="flex flex-col gap-4 xl:sticky xl:top-6 xl:self-start">
        {repositoryUrl && trend.length > 0 ? (
          <section aria-labelledby="score-trend" className="rounded-xl border border-line bg-surface p-4">
            <h2 id="score-trend" className="mb-2 text-sm font-semibold text-fg">
              {t("history.trendTitle")}
            </h2>
            <ScoreTrend runs={trend} repository={repositoryUrl.replace(/^https:\/\/github\.com\//, "")} />
          </section>
        ) : null}
        <RecentRuns
          workspaceId={workspaceId}
          query={AUDIT_HISTORY_QUERY}
          initial={history}
          hrefFor={(item) => `/repo-quality?run=${item.id}`}
          refreshKey={refreshKey}
          currentRunId={run?.id ?? null}
          onOpen={(item) => void openAudit(item)}
        />
      </aside>
    </div>
  );
}
