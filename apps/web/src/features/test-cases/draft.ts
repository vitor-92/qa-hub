import type { Automation, CaseType, Link, LinkKind, Priority, Status, Step, TestCase } from "@/lib/api";

/** A step being edited. `key` identifies it in React while it moves around. */
export interface StepDraft {
  key: string;
  action: string;
  test_data: string;
  expected_result: string;
}

export interface LinkDraft {
  key: string;
  kind: LinkKind;
  ref: string;
  title: string;
}

/** The editable state of a case form, with every field as the inputs hold it. */
export interface CaseDraft {
  title: string;
  objective: string;
  preconditions: string;
  priority: Priority;
  status: Status;
  type: CaseType;
  automation: Automation;
  /** Labels as typed, separated by commas or spaces. */
  labels: string;
  /** Minutes as typed; empty for no estimate. */
  estimate: string;
  /** Empty for no owner. */
  ownerId: string;
  /** Empty for the project root. */
  folderId: string;
  steps: StepDraft[];
  links: LinkDraft[];
}

/** What a case form sends to the API, in the shape of the create and update requests. */
export interface CaseFields {
  title: string;
  objective: string;
  preconditions: string;
  priority: Priority;
  status: Status;
  type: CaseType;
  automation: Automation;
  labels: string[];
  estimated_minutes: number | null;
  owner_id: string | null;
  folder_id: string | null;
  steps: Step[];
  links: Link[];
}

export type KeyFactory = () => string;

/** Keys unique within the page, for steps and links added while editing. */
export function createKeyFactory(prefix = "item"): KeyFactory {
  let next = 0;
  return () => `${prefix}-${++next}`;
}

export const ESTIMATE_MAX_MINUTES = 10_080;

export function emptyStep(key: string): StepDraft {
  return { key, action: "", test_data: "", expected_result: "" };
}

export function emptyLink(key: string): LinkDraft {
  return { key, kind: "jira_issue", ref: "", title: "" };
}

export function emptyDraft(newKey: KeyFactory, folderId: string | null = null): CaseDraft {
  return {
    title: "",
    objective: "",
    preconditions: "",
    priority: "medium",
    status: "draft",
    type: "functional",
    automation: "manual",
    labels: "",
    estimate: "",
    ownerId: "",
    folderId: folderId ?? "",
    steps: [emptyStep(newKey())],
    links: [],
  };
}

export function draftFromCase(testCase: TestCase, newKey: KeyFactory): CaseDraft {
  return {
    title: testCase.title,
    objective: testCase.objective,
    preconditions: testCase.preconditions,
    priority: testCase.priority,
    status: testCase.status,
    type: testCase.type,
    automation: testCase.automation,
    labels: testCase.labels.join(", "),
    estimate: testCase.estimated_minutes == null ? "" : String(testCase.estimated_minutes),
    ownerId: testCase.owner?.id ?? "",
    folderId: testCase.folder_id ?? "",
    steps: testCase.steps.map((step) => ({
      key: newKey(),
      action: step.action,
      test_data: step.test_data ?? "",
      expected_result: step.expected_result ?? "",
    })),
    links: testCase.links.map((link) => ({
      key: newKey(),
      kind: link.kind,
      ref: link.ref,
      title: link.title ?? "",
    })),
  };
}

/** Labels from free text: split on commas, semicolons and spaces, without repeats (ignoring case). */
export function parseLabels(text: string): string[] {
  const seen = new Set<string>();
  const labels: string[] = [];
  for (const label of text.split(/[\s,;]+/)) {
    const folded = label.toLowerCase();
    if (label && !seen.has(folded)) {
      seen.add(folded);
      labels.push(label);
    }
  }
  return labels;
}

/** The estimate as a number, `null` when blank, `NaN` when it is not a whole number of minutes. */
export function parseEstimate(text: string): number | null {
  const trimmed = text.trim();
  if (trimmed === "") {
    return null;
  }
  return /^\d+$/.test(trimmed) ? Number(trimmed) : Number.NaN;
}

export const isBlankStep = (step: StepDraft) =>
  !step.action.trim() && !step.test_data.trim() && !step.expected_result.trim();

export const isBlankLink = (link: LinkDraft) => !link.ref.trim();

/**
 * For each row of a list, its index in the request, or `null` for a blank row
 * that will be dropped. Maps the API's `steps[2].action` errors back to rows.
 */
export function requestIndexes<T>(items: readonly T[], isBlank: (item: T) => boolean): (number | null)[] {
  let next = 0;
  return items.map((item) => (isBlank(item) ? null : next++));
}

/**
 * The request fields for `draft`. Text is trimmed and rows left completely
 * empty are dropped, as the API would do, so comparing two results tells
 * whether a save would change anything.
 */
export function draftToFields(draft: CaseDraft): CaseFields {
  const estimate = parseEstimate(draft.estimate);
  return {
    title: draft.title.trim(),
    objective: draft.objective.trim(),
    preconditions: draft.preconditions.trim(),
    priority: draft.priority,
    status: draft.status,
    type: draft.type,
    automation: draft.automation,
    labels: parseLabels(draft.labels),
    estimated_minutes: estimate === null || Number.isNaN(estimate) ? null : estimate,
    owner_id: draft.ownerId || null,
    folder_id: draft.folderId || null,
    steps: draft.steps
      .filter((step) => !isBlankStep(step))
      .map((step) => ({
        action: step.action.trim(),
        test_data: step.test_data.trim(),
        expected_result: step.expected_result.trim(),
      })),
    links: draft.links
      .filter((link) => !isBlankLink(link))
      .map((link) => ({ kind: link.kind, ref: link.ref.trim(), title: link.title.trim() })),
  };
}

/** Whether saving `draft` would change what `saved` holds. */
export function isDirty(draft: CaseDraft, saved: CaseDraft): boolean {
  return JSON.stringify(draftToFields(draft)) !== JSON.stringify(draftToFields(saved));
}

export type DraftProblem = "titleRequired" | "estimateInvalid" | "stepActionRequired";

/**
 * Problems the form can catch before asking the API. Keys are the API's field
 * names (`title`, `steps[2].action`), so server errors land in the same place.
 */
export function draftProblems(draft: CaseDraft): Record<string, DraftProblem> {
  const problems: Record<string, DraftProblem> = {};
  if (!draft.title.trim()) {
    problems.title = "titleRequired";
  }
  const estimate = parseEstimate(draft.estimate);
  if (estimate !== null && (Number.isNaN(estimate) || estimate < 1 || estimate > ESTIMATE_MAX_MINUTES)) {
    problems.estimated_minutes = "estimateInvalid";
  }
  // Indexes as the API will see them, after empty rows are dropped.
  draft.steps
    .filter((step) => !isBlankStep(step))
    .forEach((step, index) => {
      if (!step.action.trim()) {
        problems[`steps[${index}].action`] = "stepActionRequired";
      }
    });
  return problems;
}
