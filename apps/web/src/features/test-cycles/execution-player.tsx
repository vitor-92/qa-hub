"use client";

import { useCallback, useEffect, useMemo, useRef, useState, type DragEvent } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import {
  ArrowLeft,
  ChevronLeft,
  ChevronRight,
  ClipboardCopy,
  Pause,
  Play,
  RefreshCw,
  RotateCcw,
  Timer,
  Upload,
} from "lucide-react";
import { useFormatter, useTranslations } from "next-intl";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { cn } from "@/lib/cn";
import { testCyclesApi, type Evidence, type Link as DefectLink, type StepStatus, type TestExecution } from "@/lib/api";
import type { JiraIssueStatus } from "@/lib/api/integrations";

import { JiraBugAction, type JiraBugContext } from "../integrations/jira-bug-action";
import { jiraKeysOf } from "../integrations/jira-status";
import { useIssueStatuses } from "../integrations/use-issue-statuses";

import { ActionFeedback, type Feedback } from "../settings/action-feedback";
import { PriorityBadge } from "../test-cases/badges";

import { ExecutionStatusBadge } from "./badges";
import { DefectsEditor } from "./defects-editor";
import { EVIDENCE_ACCEPT, EVIDENCE_MAX_BYTES, pastedImages, pastedName } from "./evidence";
import { EvidenceList } from "./evidence-list";
import { failure } from "./feedback";
import { Lightbox } from "./lightbox";
import {
  cycleHref,
  executionHref,
  formatDuration,
  isFinal,
  RESULT_STATUSES,
  shortcutStatus,
  STEP_STATUSES,
  type MarkableStepStatus,
  type ResultStatus,
} from "./status";

interface ExecutionPlayerProps {
  workspaceId: string;
  projectId: string;
  execution: TestExecution;
  currentUserId: string;
  canExecute: boolean;
  canManage: boolean;
  /** Jira for this project, or null when integrations are off or unreachable. */
  jira?: (JiraBugContext & { statuses: JiraIssueStatus[] }) | null;
}

const stepTones: Record<MarkableStepStatus, string> = {
  passed: "border-success bg-success/15 text-success",
  failed: "border-danger bg-danger-soft text-danger",
  blocked: "border-warning bg-warning/15 text-warning",
  skipped: "border-fg-subtle bg-surface-raised text-fg",
};

/** Whether a key press belongs to a form control rather than to the player's shortcuts. */
function isTyping(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) {
    return false;
  }
  return (
    target.isContentEditable ||
    ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName) ||
    target.closest("dialog[open]") !== null
  );
}

/**
 * Runs one execution step by step: mark each step with the keyboard or the
 * buttons, write what actually happened, attach evidence, then record the
 * overall result, which the step results suggest. Render it with
 * `key={execution.id}` so moving to another execution starts fresh.
 */
export function ExecutionPlayer({
  workspaceId,
  projectId,
  execution: loaded,
  currentUserId,
  canExecute,
  canManage,
  jira = null,
}: ExecutionPlayerProps) {
  const t = useTranslations("testCycles.player");
  const tStatus = useTranslations("testCycles.enums.executionStatus");
  const format = useFormatter();
  const router = useRouter();
  const api = useMemo(() => testCyclesApi(workspaceId, projectId), [workspaceId, projectId]);

  const [execution, setExecution] = useState(loaded);
  const [focused, setFocused] = useState(0);
  const [feedback, setFeedback] = useState<Feedback>(null);
  const [busy, setBusy] = useState(false);
  const [uploading, setUploading] = useState(0);
  const [lightbox, setLightbox] = useState<Evidence | null>(null);
  const [dragOver, setDragOver] = useState<number | "execution" | null>(null);
  const [choice, setChoice] = useState<ResultStatus | null>(null);
  const [comment, setComment] = useState(loaded.run?.comment ?? "");
  const [elapsed, setElapsed] = useState(loaded.run?.duration_seconds ?? 0);
  const [runningSince, setRunningSince] = useState<number | null>(null);
  const [now, setNow] = useState(() => Date.now());
  const stepRefs = useRef<(HTMLLIElement | null)[]>([]);
  const fileInput = useRef<HTMLInputElement>(null);
  const uploadTarget = useRef<number | null>(null);

  useEffect(() => {
    if (runningSince === null) {
      return;
    }
    const id = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, [runningSince]);

  const { run, case: pinned } = execution;
  const statuses = useIssueStatuses(workspaceId, jira?.statuses, jiraKeysOf(execution.defects), Boolean(jira?.connected));
  const steps = pinned.steps;
  const writable = canExecute && !execution.cycle.archived;
  const finished = run !== null && run !== undefined && isFinal(run.status);
  const stepStatus = (index: number): StepStatus => run?.step_results[index]?.status ?? "not_run";
  const actual = (index: number): string => run?.step_results[index]?.actual_result ?? "";
  const seconds = elapsed + (runningSince === null ? 0 : Math.floor((now - runningSince) / 1000));
  const suggestion = run?.suggested_status && isFinal(run.suggested_status) ? run.suggested_status : null;
  const selectedResult = choice ?? (finished && run ? (run.status as ResultStatus) : suggestion);

  const call = useCallback(
    async (action: () => Promise<TestExecution>, success?: string): Promise<boolean> => {
      setBusy(true);
      setFeedback(null);
      try {
        setExecution(await action());
        if (success) {
          setFeedback({ tone: "success", message: success });
        }
        return true;
      } catch (error) {
        setFeedback(failure(error));
        return false;
      } finally {
        setBusy(false);
      }
    },
    [],
  );

  const focusStep = useCallback(
    (index: number) => {
      const next = Math.max(0, Math.min(steps.length - 1, index));
      setFocused(next);
      const node = stepRefs.current[next];
      node?.focus({ preventScroll: true });
      node?.scrollIntoView({ block: "nearest", behavior: "smooth" });
    },
    [steps.length],
  );

  const markStep = useCallback(
    async (index: number, status: MarkableStepStatus) => {
      const text = execution.run?.step_results[index]?.actual_result || undefined;
      const ok = await call(() => api.recordStep(execution.id, index + 1, status, text));
      // Passing a step moves on to the next one, as a tester reads down the script.
      if (ok && status === "passed" && index < steps.length - 1) {
        focusStep(index + 1);
      }
    },
    [api, call, execution, focusStep, steps.length],
  );

  // Keyboard shortcuts: p f b s mark the focused step, arrows move between steps.
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (event.altKey || event.ctrlKey || event.metaKey || isTyping(event.target) || steps.length === 0) {
        return;
      }
      if (event.key === "ArrowDown" || event.key === "ArrowRight") {
        event.preventDefault();
        focusStep(focused + 1);
        return;
      }
      if (event.key === "ArrowUp" || event.key === "ArrowLeft") {
        event.preventDefault();
        focusStep(focused - 1);
        return;
      }
      const status = shortcutStatus(event.key);
      if (status && writable && !busy) {
        event.preventDefault();
        void markStep(focused, status);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [busy, focusStep, focused, markStep, steps.length, writable]);

  const upload = useCallback(
    async (files: readonly File[], step: number | null) => {
      for (const file of files) {
        if (file.size > EVIDENCE_MAX_BYTES) {
          setFeedback({ tone: "danger", error: { kind: "translated", key: "fileTooLarge" } });
          continue;
        }
        setUploading((count) => count + 1);
        try {
          await api.uploadEvidence(execution.id, file, file.name || pastedName(new Date(), file.type), step);
          setExecution(await api.execution(execution.id));
          setFeedback({ tone: "success", message: t("evidence.uploaded", { name: file.name || t("evidence.image") }) });
        } catch (error) {
          setFeedback(failure(error));
        } finally {
          setUploading((count) => count - 1);
        }
      }
    },
    [api, execution.id, t],
  );

  // A pasted screenshot goes to the focused step.
  useEffect(() => {
    if (!writable) {
      return;
    }
    function onPaste(event: ClipboardEvent) {
      const images = pastedImages(event.clipboardData?.items);
      if (images.length === 0) {
        return;
      }
      event.preventDefault();
      const named = images.map(
        (image) => new File([image], pastedName(new Date(), image.type), { type: image.type }),
      );
      void upload(named, steps.length > 0 ? focused + 1 : null);
    }
    window.addEventListener("paste", onPaste);
    return () => window.removeEventListener("paste", onPaste);
  }, [focused, steps.length, upload, writable]);

  function dropHandlers(target: number | "execution") {
    if (!writable) {
      return {};
    }
    return {
      onDragOver: (event: DragEvent) => {
        if (event.dataTransfer.types.includes("Files")) {
          event.preventDefault();
          setDragOver(target);
        }
      },
      onDragLeave: () => setDragOver(null),
      onDrop: (event: DragEvent) => {
        event.preventDefault();
        setDragOver(null);
        void upload(Array.from(event.dataTransfer.files), target === "execution" ? null : target + 1);
      },
    };
  }

  function pickFiles(step: number | null) {
    uploadTarget.current = step;
    fileInput.current?.click();
  }

  async function deleteEvidence(evidence: Evidence) {
    setBusy(true);
    try {
      await api.deleteEvidence(evidence);
      setExecution(await api.execution(execution.id));
    } catch (error) {
      setFeedback(failure(error));
    } finally {
      setBusy(false);
    }
  }

  async function saveResult(andNext: boolean) {
    if (!selectedResult) {
      return;
    }
    const duration = seconds > 0 ? seconds : undefined;
    if (runningSince !== null) {
      setElapsed(seconds);
      setRunningSince(null);
    }
    const ok = await call(
      () =>
        api.recordResult(execution.id, {
          status: selectedResult,
          comment,
          ...(duration === undefined ? {} : { duration_seconds: duration }),
        }),
      t("result.saved", { status: tStatus(selectedResult) }),
    );
    if (ok) {
      setChoice(null);
      router.refresh();
      if (andNext && execution.next_id) {
        router.push(executionHref(execution.cycle.key, execution.next_id));
      }
    }
  }

  async function copyBugReport() {
    try {
      const report = await api.bugReport(execution.id);
      await navigator.clipboard.writeText(report.markdown);
      setFeedback({ tone: "success", message: t("bug.copied") });
    } catch (error) {
      setFeedback(failure(error));
    }
  }

  const evidenceOf = (step: number | null) =>
    execution.evidence.filter((file) => (file.step_position ?? null) === step && file.attempt === (run?.attempt ?? 0));
  const earlierEvidence = execution.evidence.filter((file) => file.attempt !== (run?.attempt ?? 0));
  const canDelete = writable
    ? (file: Evidence) => canManage || file.uploaded_by?.id === currentUserId
    : null;
  const navLink =
    "inline-flex items-center gap-1 rounded-lg border border-line-strong bg-surface-raised px-3 py-2 text-sm font-medium text-fg hover:border-fg-subtle";

  return (
    <div className="flex flex-col gap-5">
      <nav aria-label={t("navigation")} className="flex flex-wrap items-center justify-between gap-3">
        <Link
          href={cycleHref(execution.cycle.key)}
          className="inline-flex items-center gap-1.5 text-sm text-fg-muted hover:text-fg"
        >
          <ArrowLeft aria-hidden className="size-4" />
          {t("backToCycle", { key: execution.cycle.key, name: execution.cycle.name })}
        </Link>
        <div className="flex items-center gap-2">
          <span className="text-sm text-fg-subtle">
            {t("position", { position: execution.position, total: execution.cycle_size })}
          </span>
          {execution.previous_id ? (
            <Link href={executionHref(execution.cycle.key, execution.previous_id)} className={navLink}>
              <ChevronLeft aria-hidden className="size-4" />
              {t("previous")}
            </Link>
          ) : null}
          {execution.next_id ? (
            <Link href={executionHref(execution.cycle.key, execution.next_id)} className={navLink}>
              {t("next")}
              <ChevronRight aria-hidden className="size-4" />
            </Link>
          ) : null}
        </div>
      </nav>

      <header className="rounded-xl border border-line bg-surface p-5 sm:p-6">
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div className="min-w-0">
            <p className="font-mono text-sm font-semibold text-accent">{execution.case_key}</p>
            <h1 className="mt-1 text-xl font-semibold tracking-tight text-fg sm:text-2xl">{pinned.title}</h1>
            <div className="mt-3 flex flex-wrap items-center gap-2">
              <ExecutionStatusBadge status={execution.status} />
              <PriorityBadge priority={pinned.priority} />
              <Badge tone="muted">{t("version", { version: pinned.version })}</Badge>
              {execution.cycle.environment ? (
                <Badge tone="muted">{t("environment", { value: execution.cycle.environment })}</Badge>
              ) : null}
              {execution.cycle.build ? <Badge tone="muted">{t("build", { value: execution.cycle.build })}</Badge> : null}
              {run ? <Badge tone="muted">{t("attempt", { attempt: run.attempt })}</Badge> : null}
              <span className="text-xs text-fg-subtle">
                {t("assignee", { name: execution.assignee?.name ?? t("unassigned") })}
              </span>
            </div>
          </div>
          {execution.latest_case_version > execution.case_version ? (
            <div className="flex max-w-xs flex-col items-start gap-2 rounded-lg border border-warning/50 bg-warning/10 p-3 text-sm">
              <p className="text-fg">{t("newerVersion", { version: execution.latest_case_version })}</p>
              {canManage && !execution.cycle.archived ? (
                <Button
                  size="sm"
                  variant="secondary"
                  disabled={busy}
                  onClick={() => void call(() => api.refresh(execution.id), t("refreshed"))}
                >
                  <RefreshCw aria-hidden className="size-3.5" />
                  {t("refresh")}
                </Button>
              ) : null}
            </div>
          ) : null}
        </div>
      </header>

      <ActionFeedback feedback={feedback} />
      {!writable ? <p className="text-sm text-fg-muted">{t(execution.cycle.archived ? "archived" : "readOnly")}</p> : null}

      <input
        ref={fileInput}
        type="file"
        multiple
        accept={EVIDENCE_ACCEPT}
        aria-label={t("evidence.upload")}
        className="sr-only"
        tabIndex={-1}
        onChange={(event) => {
          const files = Array.from(event.target.files ?? []);
          event.target.value = "";
          void upload(files, uploadTarget.current);
          uploadTarget.current = null;
        }}
      />

      <div className="grid gap-5 xl:grid-cols-[minmax(0,1fr)_22rem]">
        <div className="flex min-w-0 flex-col gap-5">
          {pinned.objective || pinned.preconditions ? (
            <Card title={t("preconditions")}>
              {pinned.objective ? <p className="mb-3 text-sm text-fg-muted">{pinned.objective}</p> : null}
              {pinned.preconditions ? (
                <p className="whitespace-pre-wrap text-sm text-fg">{pinned.preconditions}</p>
              ) : null}
            </Card>
          ) : null}

          <section aria-labelledby="steps-heading" className="flex flex-col gap-3">
            <div className="flex flex-wrap items-baseline justify-between gap-2">
              <h2 id="steps-heading" className="text-base font-semibold text-fg">
                {t("steps.title")}
              </h2>
              {writable && steps.length > 0 ? (
                <p className="text-xs text-fg-subtle">{t("steps.shortcuts")}</p>
              ) : null}
            </div>
            {steps.length === 0 ? (
              <p className="rounded-xl border border-dashed border-line-strong p-5 text-sm text-fg-muted">
                {t("steps.none")}
              </p>
            ) : (
              <ol className="flex flex-col gap-3">
                {steps.map((step, index) => {
                  const status = stepStatus(index);
                  const isFocused = focused === index;
                  return (
                    <li
                      key={index}
                      ref={(node) => {
                        stepRefs.current[index] = node;
                      }}
                      tabIndex={isFocused ? 0 : -1}
                      aria-current={isFocused ? "step" : undefined}
                      aria-label={t("steps.label", { position: index + 1, status: tStatus(status) })}
                      onFocus={() => setFocused(index)}
                      onClick={() => setFocused(index)}
                      {...dropHandlers(index)}
                      className={cn(
                        "rounded-xl border bg-surface p-4 outline-none transition-colors sm:p-5",
                        isFocused ? "border-accent ring-1 ring-accent" : "border-line",
                        dragOver === index && "border-dashed border-accent bg-accent-soft",
                      )}
                    >
                      <div className="flex flex-wrap items-start justify-between gap-3">
                        <div className="flex min-w-0 flex-1 gap-3">
                          <span className="grid size-7 shrink-0 place-items-center rounded-full border border-line-strong font-mono text-xs text-fg-muted">
                            {index + 1}
                          </span>
                          <div className="min-w-0 flex-1 space-y-2 text-sm">
                            <p className="whitespace-pre-wrap text-fg">{step.action}</p>
                            {step.test_data ? (
                              <p className="text-fg-muted">
                                <span className="text-xs uppercase tracking-wide text-fg-subtle">{t("steps.data")} </span>
                                <span className="whitespace-pre-wrap font-mono text-xs">{step.test_data}</span>
                              </p>
                            ) : null}
                            {step.expected_result ? (
                              <p className="text-fg-muted">
                                <span className="text-xs uppercase tracking-wide text-fg-subtle">
                                  {t("steps.expected")}{" "}
                                </span>
                                <span className="whitespace-pre-wrap">{step.expected_result}</span>
                              </p>
                            ) : null}
                          </div>
                        </div>
                        <div role="group" aria-label={t("steps.mark", { position: index + 1 })} className="flex gap-1.5">
                          {STEP_STATUSES.map((option) => (
                            <button
                              key={option}
                              type="button"
                              aria-pressed={status === option}
                              disabled={!writable || busy}
                              onClick={(event) => {
                                event.stopPropagation();
                                setFocused(index);
                                void markStep(index, option);
                              }}
                              className={cn(
                                "rounded-md border px-2.5 py-1 text-xs font-semibold transition-colors disabled:cursor-not-allowed disabled:opacity-60",
                                status === option
                                  ? stepTones[option]
                                  : "border-line-strong text-fg-muted hover:border-fg-subtle hover:text-fg",
                              )}
                            >
                              {tStatus(option)}
                              <kbd aria-hidden className="ml-1 hidden font-mono text-[0.625rem] opacity-60 sm:inline">
                                {option[0]?.toUpperCase()}
                              </kbd>
                            </button>
                          ))}
                        </div>
                      </div>

                      <div className="mt-4 grid gap-3 pl-10">
                        <div className="flex flex-col gap-1.5">
                          <label htmlFor={`actual-${index}`} className="text-xs font-medium text-fg-muted">
                            {t("steps.actual")}
                          </label>
                          <textarea
                            id={`actual-${index}`}
                            key={`${run?.id ?? "none"}-${index}-${actual(index)}`}
                            defaultValue={actual(index)}
                            readOnly={!writable}
                            rows={2}
                            placeholder={writable ? t("steps.actualPlaceholder") : undefined}
                            onFocus={() => setFocused(index)}
                            onBlur={(event) => {
                              const text = event.target.value;
                              if (writable && text !== actual(index)) {
                                void call(() => api.recordStep(execution.id, index + 1, status, text));
                              }
                            }}
                            className="w-full resize-y rounded-lg border border-line-strong bg-canvas px-3 py-2 text-sm text-fg placeholder:text-fg-subtle read-only:border-line read-only:bg-surface"
                          />
                        </div>
                        <EvidenceList
                          files={evidenceOf(index + 1)}
                          onOpen={setLightbox}
                          canDelete={canDelete}
                          onDelete={(file) => void deleteEvidence(file)}
                        />
                        {writable ? (
                          <button
                            type="button"
                            onClick={(event) => {
                              event.stopPropagation();
                              pickFiles(index + 1);
                            }}
                            className="inline-flex items-center gap-1.5 self-start text-xs text-fg-muted hover:text-accent"
                          >
                            <Upload aria-hidden className="size-3.5" />
                            {t("evidence.attachToStep", { position: index + 1 })}
                          </button>
                        ) : null}
                      </div>
                    </li>
                  );
                })}
              </ol>
            )}
          </section>

          <section
            aria-labelledby="evidence-heading"
            {...dropHandlers("execution")}
            className={cn(
              "rounded-xl border bg-surface p-5 sm:p-6",
              dragOver === "execution" ? "border-dashed border-accent bg-accent-soft" : "border-line",
            )}
          >
            <div className="mb-3 flex flex-wrap items-center justify-between gap-3">
              <h2 id="evidence-heading" className="text-base font-semibold text-fg">
                {t("evidence.title")}
              </h2>
              {writable ? (
                <Button size="sm" variant="secondary" onClick={() => pickFiles(null)}>
                  <Upload aria-hidden className="size-3.5" />
                  {t("evidence.uploadButton")}
                </Button>
              ) : null}
            </div>
            {writable ? <p className="mb-3 text-xs text-fg-subtle">{t("evidence.hint")}</p> : null}
            {uploading > 0 ? (
              <p role="status" className="mb-3 text-sm text-fg-muted">
                {t("evidence.uploading")}
              </p>
            ) : null}
            <EvidenceList
              files={evidenceOf(null)}
              onOpen={setLightbox}
              canDelete={canDelete}
              onDelete={(file) => void deleteEvidence(file)}
            />
            {evidenceOf(null).length === 0 && !writable ? (
              <p className="text-sm text-fg-subtle">{t("evidence.none")}</p>
            ) : null}
            {earlierEvidence.length > 0 ? (
              <div className="mt-4">
                <h3 className="mb-2 text-xs font-medium text-fg-subtle">{t("evidence.earlier")}</h3>
                <EvidenceList files={earlierEvidence} onOpen={setLightbox} canDelete={null} onDelete={() => {}} />
              </div>
            ) : null}
          </section>
        </div>

        <aside className="flex flex-col gap-5">
          <Card title={t("result.title")}>
            <div className="flex flex-col gap-4">
              <p className="text-sm text-fg-muted">
                {suggestion
                  ? t.rich("result.suggestion", {
                      status: tStatus(suggestion),
                      strong: (chunks) => <strong className="text-fg">{chunks}</strong>,
                    })
                  : t("result.noSuggestion")}
              </p>
              <div role="radiogroup" aria-label={t("result.status")} className="grid grid-cols-2 gap-2">
                {RESULT_STATUSES.map((option) => (
                  <button
                    key={option}
                    type="button"
                    role="radio"
                    aria-checked={selectedResult === option}
                    disabled={!writable || busy}
                    onClick={() => setChoice(option)}
                    className={cn(
                      "rounded-lg border px-3 py-2 text-sm font-semibold transition-colors disabled:cursor-not-allowed disabled:opacity-60",
                      selectedResult === option
                        ? stepTones[option]
                        : "border-line-strong text-fg-muted hover:border-fg-subtle hover:text-fg",
                    )}
                  >
                    {tStatus(option)}
                  </button>
                ))}
              </div>
              {selectedResult && suggestion && selectedResult !== suggestion ? (
                <p className="text-xs text-warning">{t("result.override")}</p>
              ) : null}
              <div className="flex flex-col gap-1.5">
                <label htmlFor="result-comment" className="text-sm font-medium text-fg">
                  {t("result.comment")}
                </label>
                <textarea
                  id="result-comment"
                  value={comment}
                  readOnly={!writable}
                  rows={3}
                  maxLength={10000}
                  onChange={(event) => setComment(event.target.value)}
                  className="w-full resize-y rounded-lg border border-line-strong bg-canvas px-3 py-2 text-sm text-fg read-only:border-line read-only:bg-surface"
                />
              </div>
              <div className="flex items-center justify-between gap-3 rounded-lg border border-line px-3 py-2">
                <span className="inline-flex items-center gap-2 text-sm text-fg-muted">
                  <Timer aria-hidden className="size-4" />
                  <span className="sr-only">{t("timer.label")}</span>
                  <span role="timer" className="font-mono tabular-nums text-fg">
                    {formatDuration(seconds)}
                  </span>
                </span>
                {writable ? (
                  <div className="flex gap-1">
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => {
                        if (runningSince === null) {
                          setNow(Date.now());
                          setRunningSince(Date.now());
                        } else {
                          setElapsed(seconds);
                          setRunningSince(null);
                        }
                      }}
                    >
                      {runningSince === null ? (
                        <>
                          <Play aria-hidden className="size-3.5" />
                          {t("timer.start")}
                        </>
                      ) : (
                        <>
                          <Pause aria-hidden className="size-3.5" />
                          {t("timer.stop")}
                        </>
                      )}
                    </Button>
                    {seconds > 0 && runningSince === null ? (
                      <Button size="sm" variant="ghost" onClick={() => setElapsed(0)} aria-label={t("timer.reset")}>
                        <RotateCcw aria-hidden className="size-3.5" />
                      </Button>
                    ) : null}
                  </div>
                ) : null}
              </div>
              {writable ? (
                <div className="flex flex-wrap gap-2">
                  <Button disabled={busy || !selectedResult} onClick={() => void saveResult(false)}>
                    {t("result.save")}
                  </Button>
                  {execution.next_id ? (
                    <Button
                      variant="secondary"
                      disabled={busy || !selectedResult}
                      onClick={() => void saveResult(true)}
                    >
                      {t("result.saveAndNext")}
                    </Button>
                  ) : null}
                </div>
              ) : null}
              {finished && writable ? (
                <Button
                  variant="ghost"
                  size="sm"
                  className="self-start"
                  disabled={busy}
                  onClick={() => void call(() => api.rerun(execution.id), t("result.rerunStarted"))}
                >
                  <RotateCcw aria-hidden className="size-3.5" />
                  {t("result.rerun")}
                </Button>
              ) : null}
              {run?.executed_at ? (
                <p className="text-xs text-fg-subtle">
                  {t("result.recorded", {
                    name: run.executed_by?.name ?? "–",
                    when: format.dateTime(new Date(run.executed_at), { dateStyle: "medium", timeStyle: "short" }),
                  })}
                </p>
              ) : null}
            </div>
          </Card>

          <Card title={t("defects.heading")}>
            <DefectsEditor
              defects={execution.defects}
              statuses={statuses}
              onChange={
                writable
                  ? (defects: DefectLink[]) => call(() => api.setDefects(execution.id, defects), t("defects.saved"))
                  : null
              }
            />
          </Card>

          <Card title={t("bug.title")}>
            <div className="flex flex-col gap-2">
              <Button variant="secondary" size="sm" className="self-start" onClick={() => void copyBugReport()}>
                <ClipboardCopy aria-hidden className="size-3.5" />
                {t("bug.copy")}
              </Button>
              <JiraBugAction
                workspaceId={workspaceId}
                projectId={projectId}
                executionId={execution.id}
                jira={jira}
                canFile={writable}
                hasResult={finished}
                onCreated={(updated) => {
                  setExecution(updated);
                  router.refresh();
                }}
              />
            </div>
          </Card>

          {execution.history.length > 0 ? (
            <Card title={t("history.title")}>
              <ol className="flex flex-col gap-2 text-sm">
                {execution.history.map((attempt) => (
                  <li key={attempt.id} className="flex flex-wrap items-center gap-2">
                    <span className="font-mono text-xs text-fg-subtle">#{attempt.attempt}</span>
                    <ExecutionStatusBadge status={attempt.status} />
                    {attempt.status_overridden ? <Badge tone="warning">{t("history.overridden")}</Badge> : null}
                    <span className="text-xs text-fg-subtle">
                      {attempt.executed_at
                        ? t("history.by", {
                            name: attempt.executed_by?.name ?? "–",
                            when: format.dateTime(new Date(attempt.executed_at), {
                              dateStyle: "short",
                              timeStyle: "short",
                            }),
                          })
                        : t("history.open")}
                    </span>
                  </li>
                ))}
              </ol>
            </Card>
          ) : null}
        </aside>
      </div>

      <Lightbox evidence={lightbox} onClose={() => setLightbox(null)} />
    </div>
  );
}
