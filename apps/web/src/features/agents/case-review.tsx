"use client";

import { useEffect, useMemo, useState } from "react";
import Link from "next/link";
import { CheckCircle2, CircleHelp, Plus, Trash2 } from "lucide-react";
import { useTranslations } from "next-intl";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { SelectField } from "@/components/ui/select-field";
import { TextField } from "@/components/ui/text-field";
import { TextareaField } from "@/components/ui/textarea-field";
import { casePath } from "@/features/test-cases/case-key";
import {
  agentRunsApi,
  testLibraryApi,
  type AgentRun,
  type SavedCase,
  type TestFolder,
} from "@/lib/api";
import { selectProject } from "@/lib/project/actions";

import { editsOf, toCard, type CardState } from "./case-edits";
import { toTestCaseSet, type Priority } from "./outputs";
import { describeRunError, type RunErrorDescription } from "./run-error";
import { RunErrorAlert } from "./run-error-alert";

const PRIORITIES: readonly Priority[] = ["critical", "high", "medium", "low"];
const TECHNIQUES = [
  "equivalence_partitioning",
  "boundary_values",
  "decision_table",
  "state_transition",
  "pairwise",
  "flow",
  "error_guessing",
  "permissions",
] as const;

interface CaseReviewProps {
  workspaceId: string;
  run: AgentRun;
  projects: readonly { id: string; key: string; name: string }[];
  defaultProjectId: string | null;
  canWrite: boolean;
}

/** Generated cases as editable cards; the selected ones are saved to the library. */
export function CaseReview({ workspaceId, run, projects, defaultProjectId, canWrite }: CaseReviewProps) {
  const t = useTranslations("agents.review");
  const tPriority = useTranslations("testCases.enums.priority");
  const tTechnique = useTranslations("agents.techniques");
  const set = useMemo(() => toTestCaseSet(run.output), [run.output]);
  const [cards, setCards] = useState<CardState[]>(() => set?.testCases.map(toCard) ?? []);
  const [projectId, setProjectId] = useState(
    run.project_id && projects.some((project) => project.id === run.project_id)
      ? run.project_id
      : (defaultProjectId ?? projects[0]?.id ?? ""),
  );
  const [folders, setFolders] = useState<TestFolder[]>([]);
  const [folderId, setFolderId] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<RunErrorDescription | null>(null);
  const [saved, setSaved] = useState<SavedCase[] | null>(null);

  useEffect(() => {
    if (!projectId) {
      return;
    }
    let current = true;
    testLibraryApi(workspaceId, projectId)
      .listFolders()
      .then((list) => {
        if (current) {
          setFolders(list);
          setFolderId("");
        }
      })
      .catch(() => {
        if (current) {
          setFolders([]);
        }
      });
    return () => {
      current = false;
    };
  }, [workspaceId, projectId]);

  if (!set) {
    return <p className="text-sm text-fg-muted">{t("noCases")}</p>;
  }
  const selectedCount = cards.filter((card) => card.selected).length;

  function update(index: number, change: Partial<CardState>) {
    setCards((current) => current.map((card) => (card.index === index ? { ...card, ...change } : card)));
  }

  async function save() {
    if (!set) {
      return;
    }
    setSaving(true);
    setError(null);
    try {
      const result = await agentRunsApi(workspaceId).saveCases(projectId, run.id, {
        folder_id: folderId || null,
        cases: cards
          .filter((card) => card.selected)
          .map((card) => {
            const original = set.testCases[card.index];
            return { index: card.index, edits: original ? editsOf(card, original) : null };
          }),
      });
      // Case pages show the active project's cases.
      await selectProject(projectId);
      setSaved(result.created);
    } catch (caught) {
      setError(describeRunError(caught));
    } finally {
      setSaving(false);
    }
  }

  const folderPath = (folder: TestFolder): string => {
    const parent = folders.find((candidate) => candidate.id === folder.parent_id);
    return parent ? `${folderPath(parent)} / ${folder.name}` : folder.name;
  };

  return (
    <section aria-labelledby="review-title" className="flex flex-col gap-5">
      <header className="flex flex-col gap-2">
        <h2 id="review-title" className="text-lg font-semibold text-fg">
          {t("title", { count: set.testCases.length })}
        </h2>
        {set.summary ? <p className="max-w-3xl text-sm text-fg-muted">{set.summary}</p> : null}
        <p className="text-xs text-fg-subtle">{t("untrusted")}</p>
      </header>

      {set.openQuestions.length > 0 ? (
        <section aria-labelledby="open-questions" className="rounded-xl border border-warning/40 bg-warning/5 p-4">
          <h3 id="open-questions" className="flex items-center gap-2 text-sm font-semibold text-fg">
            <CircleHelp aria-hidden className="size-4 text-warning" />
            {t("openQuestions")}
          </h3>
          <ul className="mt-2 flex flex-col gap-2 text-sm">
            {set.openQuestions.map((question) => (
              <li key={question.question}>
                <span className="font-medium text-fg">{question.question}</span>{" "}
                <span className="text-fg-muted">{question.whyItMatters}</span>
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      {saved ? (
        <section role="status" aria-labelledby="saved-title" className="rounded-xl border border-success/50 bg-surface p-4">
          <h3 id="saved-title" className="flex items-center gap-2 text-sm font-semibold text-fg">
            <CheckCircle2 aria-hidden className="size-4 text-success" />
            {t("saved", { count: saved.length })}
          </h3>
          <ul className="mt-2 flex flex-col gap-1 text-sm">
            {saved.map((item) => (
              <li key={item.id}>
                <Link href={casePath(item.key)} className="font-mono text-xs font-semibold text-accent hover:underline">
                  {item.key}
                </Link>{" "}
                <span className="text-fg">{item.title}</span>
              </li>
            ))}
          </ul>
          <Link href="/tests/cases" className="mt-3 inline-block text-sm font-medium text-accent hover:underline">
            {t("openLibrary")}
          </Link>
        </section>
      ) : null}

      <ol className="flex flex-col gap-4">
        {cards.map((card) => {
          const original = set.testCases[card.index];
          return (
            <li
              key={card.index}
              data-testid="generated-case"
              className={
                card.selected
                  ? "rounded-xl border border-accent/40 bg-surface p-4"
                  : "rounded-xl border border-line bg-surface/50 p-4 opacity-70"
              }
            >
              <div className="flex flex-wrap items-start gap-3">
                <input
                  type="checkbox"
                  className="mt-3 size-4 accent-[var(--qa-accent)]"
                  checked={card.selected}
                  disabled={saved !== null}
                  aria-label={t("select", { title: card.title })}
                  onChange={(event) => update(card.index, { selected: event.target.checked })}
                />
                <div className="flex min-w-0 flex-1 flex-col gap-3">
                  <TextField
                    label={t("fields.title")}
                    name={`title-${card.index}`}
                    value={card.title}
                    readOnly={saved !== null}
                    onChange={(event) => update(card.index, { title: event.target.value })}
                  />
                  <div className="grid gap-3 sm:grid-cols-2">
                    <SelectField
                      label={t("fields.priority")}
                      value={card.priority}
                      disabled={saved !== null}
                      options={PRIORITIES.map((priority) => ({ value: priority, label: tPriority(priority) }))}
                      onChange={(event) => update(card.index, { priority: event.target.value as Priority })}
                    />
                    <SelectField
                      label={t("fields.technique")}
                      value={card.technique}
                      disabled={saved !== null}
                      options={[
                        ...(TECHNIQUES.includes(card.technique as (typeof TECHNIQUES)[number])
                          ? []
                          : [{ value: card.technique, label: card.technique }]),
                        ...TECHNIQUES.map((technique) => ({ value: technique, label: tTechnique(technique) })),
                      ]}
                      onChange={(event) => update(card.index, { technique: event.target.value })}
                    />
                  </div>
                  {original?.objective ? (
                    <p className="text-sm text-fg-muted">
                      <span className="font-medium text-fg">{t("fields.objective")}: </span>
                      {original.objective}
                    </p>
                  ) : null}
                  <TextareaField
                    label={t("fields.preconditions")}
                    hint={t("onePerLine")}
                    value={card.preconditions}
                    readOnly={saved !== null}
                    onChange={(event) => update(card.index, { preconditions: event.target.value })}
                  />
                  <fieldset className="flex flex-col gap-2">
                    <legend className="mb-1 text-sm font-medium text-fg">{t("fields.steps")}</legend>
                    {card.steps.map((step, stepIndex) => (
                      <div key={stepIndex} className="grid gap-2 sm:grid-cols-[2rem_1fr_1fr_auto]">
                        <span className="pt-2 font-mono text-xs text-fg-subtle">{stepIndex + 1}.</span>
                        <TextareaField
                          label={t("fields.action", { n: stepIndex + 1 })}
                          labelHidden
                          rows={2}
                          value={step.action}
                          readOnly={saved !== null}
                          onChange={(event) =>
                            update(card.index, {
                              steps: card.steps.map((item, i) =>
                                i === stepIndex ? { ...item, action: event.target.value } : item,
                              ),
                            })
                          }
                        />
                        <TextareaField
                          label={t("fields.expected", { n: stepIndex + 1 })}
                          labelHidden
                          rows={2}
                          value={step.expected}
                          readOnly={saved !== null}
                          onChange={(event) =>
                            update(card.index, {
                              steps: card.steps.map((item, i) =>
                                i === stepIndex ? { ...item, expected: event.target.value } : item,
                              ),
                            })
                          }
                        />
                        {saved === null ? (
                          <Button
                            variant="ghost"
                            size="sm"
                            aria-label={t("removeStep", { n: stepIndex + 1 })}
                            onClick={() =>
                              update(card.index, { steps: card.steps.filter((_, i) => i !== stepIndex) })
                            }
                          >
                            <Trash2 aria-hidden className="size-3.5" />
                          </Button>
                        ) : null}
                      </div>
                    ))}
                    {saved === null ? (
                      <Button
                        variant="ghost"
                        size="sm"
                        className="self-start"
                        onClick={() => update(card.index, { steps: [...card.steps, { action: "", expected: "" }] })}
                      >
                        <Plus aria-hidden className="size-3.5" />
                        {t("addStep")}
                      </Button>
                    ) : null}
                  </fieldset>
                  {original && original.testData.length > 0 ? (
                    <div className="text-xs text-fg-muted">
                      <span className="font-medium text-fg">{t("fields.testData")}: </span>
                      {original.testData.map((data) => `${data.name} = ${data.value}`).join(" · ")}
                    </div>
                  ) : null}
                  <div className="flex flex-wrap gap-1.5">
                    {original?.automationLevel ? <Badge tone="muted">{original.automationLevel}</Badge> : null}
                    {original?.tags.map((tag) => (
                      <Badge key={tag} tone="muted">
                        {tag}
                      </Badge>
                    ))}
                  </div>
                </div>
              </div>
            </li>
          );
        })}
      </ol>

      {set.coverageNotes.length > 0 ? (
        <section aria-labelledby="coverage-notes">
          <h3 id="coverage-notes" className="text-sm font-semibold text-fg">
            {t("coverageNotes")}
          </h3>
          <ul className="mt-1 list-disc pl-5 text-sm text-fg-muted">
            {set.coverageNotes.map((note) => (
              <li key={note}>{note}</li>
            ))}
          </ul>
        </section>
      ) : null}

      {canWrite && saved === null ? (
        <div className="sticky bottom-0 -mx-1 flex flex-col gap-3 border-t border-line bg-canvas px-1 py-4">
          <RunErrorAlert error={error} />
          {projects.length === 0 ? (
            <p className="text-sm text-fg-muted">{t("noProject")}</p>
          ) : (
            <div className="flex flex-wrap items-end gap-3">
              <div className="w-60">
                <SelectField
                  label={t("project")}
                  value={projectId}
                  options={projects.map((project) => ({ value: project.id, label: `${project.key} · ${project.name}` }))}
                  onChange={(event) => setProjectId(event.target.value)}
                />
              </div>
              <div className="w-60">
                <SelectField
                  label={t("folder")}
                  value={folderId}
                  options={[
                    { value: "", label: t("rootFolder") },
                    ...folders
                      .map((folder) => ({ value: folder.id, label: folderPath(folder) }))
                      .sort((a, b) => a.label.localeCompare(b.label)),
                  ]}
                  onChange={(event) => setFolderId(event.target.value)}
                />
              </div>
              <Button onClick={() => void save()} disabled={saving || selectedCount === 0 || !projectId}>
                {saving ? t("saving") : t("save", { count: selectedCount })}
              </Button>
            </div>
          )}
        </div>
      ) : null}
      {!canWrite ? <p className="text-sm text-fg-muted">{t("readOnly")}</p> : null}
    </section>
  );
}
