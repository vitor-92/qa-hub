import type { CaseEdits } from "@/lib/api";

import type { GeneratedCase, Priority } from "./outputs";

/** A generated case as the reviewer edits it. */
export interface CardState {
  index: number;
  selected: boolean;
  title: string;
  priority: Priority;
  technique: string;
  preconditions: string;
  steps: { action: string; expected: string }[];
}

export function toCard(testCase: GeneratedCase, index: number): CardState {
  return {
    index,
    selected: true,
    title: testCase.title,
    priority: testCase.priority,
    technique: testCase.technique,
    preconditions: testCase.preconditions.join("\n"),
    steps: testCase.steps.map((step) => ({ ...step })),
  };
}

/** A label as the API writes it: one lowercase token. */
function asLabel(text: string): string {
  return text
    .trim()
    .toLowerCase()
    .replace(/[\s,;_]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 40);
}

/** Only what the reviewer changed; the API maps the rest from the generated case. */
export function editsOf(card: CardState, original: GeneratedCase): CaseEdits | null {
  const edits: CaseEdits = {};
  if (card.title !== original.title) {
    edits.title = card.title;
  }
  if (card.priority !== original.priority) {
    edits.priority = card.priority;
  }
  if (card.preconditions !== original.preconditions.join("\n")) {
    edits.preconditions = card.preconditions
      .split("\n")
      .map((line) => line.trim())
      .filter(Boolean)
      .map((line) => `- ${line}`)
      .join("\n");
  }
  const stepsChanged =
    card.steps.length !== original.steps.length ||
    card.steps.some(
      (step, index) => step.action !== original.steps[index]?.action || step.expected !== original.steps[index]?.expected,
    );
  if (stepsChanged) {
    edits.steps = card.steps.map((step) => ({ action: step.action, expected_result: step.expected, test_data: "" }));
  }
  if (card.technique !== original.technique) {
    edits.labels = [card.technique, ...original.tags].map(asLabel).filter(Boolean);
  }
  return Object.keys(edits).length === 0 ? null : edits;
}
