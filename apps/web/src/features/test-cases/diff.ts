import type { Automation, CaseContent, CaseType, Link, Priority, Status } from "@/lib/api";

/** A version's content with every optional part filled in. */
export interface FullContent {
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
  steps: { action: string; test_data: string; expected_result: string }[];
  links: { kind: Link["kind"]; ref: string; title: string }[];
}

/** Snapshots written by older versions may lack fields; read them with the API's defaults. */
export function fullContent(content: CaseContent): FullContent {
  return {
    title: content.title,
    objective: content.objective ?? "",
    preconditions: content.preconditions ?? "",
    priority: content.priority ?? "medium",
    status: content.status ?? "draft",
    type: content.type ?? "functional",
    automation: content.automation ?? "manual",
    labels: content.labels ?? [],
    estimated_minutes: content.estimated_minutes ?? null,
    owner_id: content.owner_id ?? null,
    steps: (content.steps ?? []).map((step) => ({
      action: step.action,
      test_data: step.test_data ?? "",
      expected_result: step.expected_result ?? "",
    })),
    links: (content.links ?? []).map((link) => ({ kind: link.kind, ref: link.ref, title: link.title ?? "" })),
  };
}

export const DIFF_FIELDS = [
  "title",
  "objective",
  "preconditions",
  "priority",
  "status",
  "type",
  "automation",
  "labels",
  "estimated_minutes",
  "owner_id",
] as const;
export type DiffField = (typeof DIFF_FIELDS)[number];

export interface FieldDiff<F extends DiffField = DiffField> {
  field: F;
  before: FullContent[F];
  after: FullContent[F];
  changed: boolean;
}

export type Step = FullContent["steps"][number];
export type ChangeKind = "same" | "added" | "removed" | "changed";

export interface StepDiff {
  kind: ChangeKind;
  before: Step | null;
  after: Step | null;
  /** 1-based step numbers in each version, `null` where the step does not exist. */
  beforeNumber: number | null;
  afterNumber: number | null;
}

export interface LinkDiff {
  kind: ChangeKind;
  before: FullContent["links"][number] | null;
  after: FullContent["links"][number] | null;
}

export interface VersionDiff {
  fields: FieldDiff[];
  steps: StepDiff[];
  links: LinkDiff[];
  /** Whether anything differs at all. */
  changed: boolean;
}

const sameStep = (a: Step, b: Step) =>
  a.action === b.action && a.test_data === b.test_data && a.expected_result === b.expected_result;

/**
 * Lines the two step lists up like a text diff: the longest run of identical
 * steps stays put, and around it a removed step followed by an added one is
 * shown as one changed step, which is how people read an edited step.
 */
export function diffSteps(before: readonly Step[], after: readonly Step[]): StepDiff[] {
  // lcs[i][j]: length of the longest common subsequence of before[i..] and after[j..].
  const lcs = Array.from({ length: before.length + 1 }, () => new Array<number>(after.length + 1).fill(0));
  for (let i = before.length - 1; i >= 0; i--) {
    for (let j = after.length - 1; j >= 0; j--) {
      lcs[i]![j] = sameStep(before[i]!, after[j]!)
        ? lcs[i + 1]![j + 1]! + 1
        : Math.max(lcs[i + 1]![j]!, lcs[i]![j + 1]!);
    }
  }

  const result: StepDiff[] = [];
  let removed: number[] = [];
  let added: number[] = [];
  const flush = () => {
    const paired = Math.min(removed.length, added.length);
    for (let k = 0; k < paired; k++) {
      const [i, j] = [removed[k]!, added[k]!];
      result.push({ kind: "changed", before: before[i]!, after: after[j]!, beforeNumber: i + 1, afterNumber: j + 1 });
    }
    for (const i of removed.slice(paired)) {
      result.push({ kind: "removed", before: before[i]!, after: null, beforeNumber: i + 1, afterNumber: null });
    }
    for (const j of added.slice(paired)) {
      result.push({ kind: "added", before: null, after: after[j]!, beforeNumber: null, afterNumber: j + 1 });
    }
    removed = [];
    added = [];
  };

  let i = 0;
  let j = 0;
  while (i < before.length || j < after.length) {
    if (i < before.length && j < after.length && sameStep(before[i]!, after[j]!)) {
      flush();
      result.push({ kind: "same", before: before[i]!, after: after[j]!, beforeNumber: i + 1, afterNumber: j + 1 });
      i++;
      j++;
    } else if (j < after.length && (i >= before.length || lcs[i]![j + 1]! >= lcs[i + 1]![j]!)) {
      added.push(j++);
    } else {
      removed.push(i++);
    }
  }
  flush();
  return result;
}

/** Links matched by kind and reference; a new title on the same reference is a change. */
export function diffLinks(before: FullContent["links"], after: FullContent["links"]): LinkDiff[] {
  const id = (link: FullContent["links"][number]) => `${link.kind}\u0000${link.ref}`;
  const previous = new Map(before.map((link) => [id(link), link]));
  const current = new Set(after.map(id));

  const diffs: LinkDiff[] = after.map((link) => {
    const old = previous.get(id(link));
    if (!old) {
      return { kind: "added", before: null, after: link };
    }
    return { kind: old.title === link.title ? "same" : "changed", before: old, after: link };
  });
  for (const link of before) {
    if (!current.has(id(link))) {
      diffs.push({ kind: "removed", before: link, after: null });
    }
  }
  return diffs;
}

function sameValue(a: unknown, b: unknown): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/** Everything that differs between two versions of a case. */
export function diffVersions(before: CaseContent, after: CaseContent): VersionDiff {
  const a = fullContent(before);
  const b = fullContent(after);

  const fields = DIFF_FIELDS.map((field) => ({
    field,
    before: a[field],
    after: b[field],
    changed: !sameValue(a[field], b[field]),
  })) as FieldDiff[];
  const steps = diffSteps(a.steps, b.steps);
  const links = diffLinks(a.links, b.links);

  return {
    fields,
    steps,
    links,
    changed:
      fields.some((diff) => diff.changed) ||
      steps.some((diff) => diff.kind !== "same") ||
      links.some((diff) => diff.kind !== "same"),
  };
}
