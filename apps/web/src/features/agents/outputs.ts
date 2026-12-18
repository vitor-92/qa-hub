/**
 * Shapes of agent task outputs, read defensively. The agents service
 * validates every output against its contract, but the text inside is
 * written by a model: it is rendered as text, never as HTML, and anything
 * that does not have the expected shape is dropped rather than trusted.
 */

export type Priority = "critical" | "high" | "medium" | "low";
export type Severity = "high" | "medium" | "low";

export interface GeneratedStep {
  action: string;
  expected: string;
}

export interface GeneratedCase {
  title: string;
  objective: string;
  technique: string;
  priority: Priority;
  preconditions: string[];
  steps: GeneratedStep[];
  testData: { name: string; value: string; reason: string }[];
  automationLevel: string;
  tags: string[];
}

export interface OpenQuestion {
  question: string;
  whyItMatters: string;
}

export interface TestCaseSet {
  summary: string;
  testCases: GeneratedCase[];
  openQuestions: OpenQuestion[];
  coverageNotes: string[];
}

export interface AuditFinding {
  title: string;
  category: string;
  severity: Severity;
  evidence: string[];
  impact: string;
  recommendation: string;
}

export interface RepoAudit {
  verdict: string;
  stack: { languages: string[]; testFrameworks: string[]; testCommands: string[] };
  inventory: { level: string; testFiles: number; testCases: number }[];
  untestedModules: { path: string; risk: Severity; reason: string }[];
  findings: AuditFinding[];
  strengths: string[];
  reliabilityScore: number;
  limitations: string[];
}

export interface PlanItem {
  target: string;
  level: string;
  priority: Priority;
  cases: string[];
}

export interface TestPlan {
  currentRisk: string;
  milestones: { goal: string; size: string; items: PlanItem[] }[];
  acceptedRisks: { area: string; reason: string }[];
  guardrails: string[];
}

export interface TestDocument {
  title: string;
  summary: string;
  markdown: string;
}

export interface Smell {
  kind: string;
  severity: string;
  path: string;
  line: number;
  message: string;
}

export interface StaticFacts {
  summary: { testFiles: number; testCases: number; sourceFiles: number; smells: number; untestedModules: number };
  testsByLevel: { level: string; testFiles: number; testCases: number }[];
  frameworks: string[];
  ci: { providers: string[]; runsTests: boolean };
  smells: { total: number; shown: Smell[] };
  untested: { total: number; shown: { path: string; codeLines: number }[] };
  coverage: { format: string; linePercent: number | null; linesFound: number; linesHit: number; branchPercent: number | null }[];
  analyzerVersion: string;
}

export type StaticAnalysis = { status: "ok"; facts: StaticFacts } | { status: "unavailable" | "failed"; reason: string };

type Json = Record<string, unknown>;

function isRecord(value: unknown): value is Json {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function text(value: unknown): string {
  return typeof value === "string" ? value : "";
}

function count(value: unknown): number {
  return typeof value === "number" && Number.isFinite(value) ? value : 0;
}

function texts(value: unknown): string[] {
  return Array.isArray(value) ? value.filter((item): item is string => typeof item === "string") : [];
}

function records(value: unknown): Json[] {
  return Array.isArray(value) ? value.filter(isRecord) : [];
}

function oneOf<T extends string>(value: unknown, allowed: readonly T[], fallback: T): T {
  return allowed.includes(value as T) ? (value as T) : fallback;
}

const PRIORITIES = ["critical", "high", "medium", "low"] as const;
const SEVERITIES = ["high", "medium", "low"] as const;

export function toTestCaseSet(output: unknown): TestCaseSet | null {
  if (!isRecord(output) || !Array.isArray(output.testCases)) {
    return null;
  }
  return {
    summary: text(output.summary),
    testCases: records(output.testCases).map((item) => ({
      title: text(item.title),
      objective: text(item.objective),
      technique: text(item.technique),
      priority: oneOf(item.priority, PRIORITIES, "medium"),
      preconditions: texts(item.preconditions),
      steps: records(item.steps).map((step) => ({ action: text(step.action), expected: text(step.expected) })),
      testData: records(item.testData).map((data) => ({
        name: text(data.name),
        value: text(data.value),
        reason: text(data.reason),
      })),
      automationLevel: isRecord(item.automation) ? text(item.automation.level) : "",
      tags: texts(item.tags),
    })),
    openQuestions: records(output.openQuestions).map((item) => ({
      question: text(item.question),
      whyItMatters: text(item.whyItMatters),
    })),
    coverageNotes: texts(output.coverageNotes),
  };
}

export function toRepoAudit(output: unknown): RepoAudit | null {
  if (!isRecord(output) || typeof output.reliabilityScore !== "number") {
    return null;
  }
  const stack = isRecord(output.stack) ? output.stack : {};
  return {
    verdict: text(output.verdict),
    stack: {
      languages: texts(stack.languages),
      testFrameworks: texts(stack.testFrameworks),
      testCommands: texts(stack.testCommands),
    },
    inventory: records(output.inventory).map((item) => ({
      level: text(item.level),
      testFiles: count(item.testFiles),
      testCases: count(item.testCases),
    })),
    untestedModules: records(output.untestedModules).map((item) => ({
      path: text(item.path),
      risk: oneOf(item.risk, SEVERITIES, "medium"),
      reason: text(item.reason),
    })),
    findings: records(output.findings).map((item) => ({
      title: text(item.title),
      category: text(item.category),
      severity: oneOf(item.severity, SEVERITIES, "medium"),
      evidence: texts(item.evidence),
      impact: text(item.impact),
      recommendation: text(item.recommendation),
    })),
    strengths: texts(output.strengths),
    reliabilityScore: Math.max(0, Math.min(100, Math.round(output.reliabilityScore))),
    limitations: texts(output.limitations),
  };
}

export function toTestPlan(output: unknown): TestPlan | null {
  if (!isRecord(output) || !Array.isArray(output.milestones)) {
    return null;
  }
  return {
    currentRisk: text(output.currentRisk),
    milestones: records(output.milestones).map((milestone) => ({
      goal: text(milestone.goal),
      size: text(milestone.size),
      items: records(milestone.items).map((item) => ({
        target: text(item.target),
        level: text(item.level),
        priority: oneOf(item.priority, PRIORITIES, "medium"),
        cases: texts(item.cases),
      })),
    })),
    acceptedRisks: records(output.acceptedRisks).map((item) => ({ area: text(item.area), reason: text(item.reason) })),
    guardrails: texts(output.guardrails),
  };
}

export function toTestDocument(output: unknown): TestDocument | null {
  if (!isRecord(output) || typeof output.markdown !== "string") {
    return null;
  }
  return { title: text(output.title), summary: text(output.summary), markdown: output.markdown };
}

export function toStaticAnalysis(value: unknown): StaticAnalysis | null {
  if (!isRecord(value)) {
    return null;
  }
  if (value.status !== "ok") {
    return { status: value.status === "failed" ? "failed" : "unavailable", reason: text(value.reason) };
  }
  const facts = isRecord(value.facts) ? value.facts : {};
  const summary = isRecord(facts.summary) ? facts.summary : {};
  const ci = isRecord(facts.ci) ? facts.ci : {};
  const smells = isRecord(facts.smells) ? facts.smells : {};
  const untested = isRecord(facts.untestedModules) ? facts.untestedModules : {};
  const analyzer = isRecord(facts.analyzer) ? facts.analyzer : {};
  return {
    status: "ok",
    facts: {
      summary: {
        testFiles: count(summary.testFiles),
        testCases: count(summary.testCases),
        sourceFiles: count(summary.sourceFiles),
        smells: count(summary.smells),
        untestedModules: count(summary.untestedModules),
      },
      testsByLevel: records(facts.testsByLevel).map((item) => ({
        level: text(item.level),
        testFiles: count(item.testFiles),
        testCases: count(item.testCases),
      })),
      frameworks: records(facts.frameworks).map((item) => text(item.name)).filter(Boolean),
      ci: { providers: texts(ci.providers), runsTests: ci.runsTests === true },
      smells: {
        total: count(smells.total),
        shown: records(smells.shown).map((item) => ({
          kind: text(item.kind),
          severity: text(item.severity),
          path: text(item.path),
          line: count(item.line),
          message: text(item.message),
        })),
      },
      untested: {
        total: count(untested.total),
        shown: records(untested.shown).map((item) => ({ path: text(item.path), codeLines: count(item.codeLines) })),
      },
      coverage: records(facts.coverage).map((item) => {
        const totals = isRecord(item.totals) ? item.totals : {};
        return {
          format: text(item.format),
          linePercent: typeof totals.linePercent === "number" ? totals.linePercent : null,
          linesFound: count(totals.linesFound),
          linesHit: count(totals.linesHit),
          branchPercent: typeof totals.branchPercent === "number" ? totals.branchPercent : null,
        };
      }),
      analyzerVersion: text(analyzer.version),
    },
  };
}

/** A one-line description of a progress event's payload. */
export function describeEvent(payload: Record<string, unknown>): { kind: string; text: string } {
  const kind = text(payload.type) || "status";
  switch (kind) {
    case "tool":
      return { kind, text: [text(payload.tool), text(payload.summary)].filter(Boolean).join(": ") };
    case "subagent":
      return { kind, text: [text(payload.name), text(payload.task)].filter(Boolean).join(": ") };
    case "denied":
      return { kind, text: [text(payload.tool), text(payload.reason)].filter(Boolean).join(": ") };
    case "text":
      return { kind, text: text(payload.text) };
    default:
      return { kind, text: text(payload.message) };
  }
}
