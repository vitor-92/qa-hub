import { existsSync, statSync } from "node:fs";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";

import { z } from "zod";

import { isInside } from "../providers/workspace-guard.ts";
import { SpawnError, spawnCapped } from "./spawn-capped.ts";

/**
 * Static facts about a repository's tests from `qa-analyze`
 * (`crates/repo-analyzer`), computed before the model starts. Counting files,
 * cases and `setTimeout` calls is slow and non-deterministic work for a model
 * and takes milliseconds for the analyzer, and every fact carries a
 * `file:line` that can be checked. The model still judges risk and impact;
 * the facts tell it where to look.
 */

/** Monorepo root, where `cargo build` puts `target/`. */
export const REPO_ROOT = path.resolve(import.meta.dirname, "../../../..");

export const ANALYZER_LIMITS = {
  timeoutMs: 60_000,
  /** The JSON of a large monorepo is a few MB; anything far above is suspect. */
  maxOutputBytes: 16 * 1024 * 1024,
  /** Uploaded coverage report, after it reached the service. */
  maxCoverageBytes: 5 * 1024 * 1024,
  /** Untested modules the analyzer lists, before trimming for the model. */
  maxUntested: 50,
};

/** How much of the report reaches the model. */
export const PROMPT_LIMITS = { smells: 25, untestedModules: 15, leastCoveredFiles: 10, warnings: 10, evidence: 3 };

// The parts of the analyzer's JSON (schemaVersion 1) this service uses. Enum
// values are plain strings and unknown keys are dropped, so a newer analyzer
// that adds a smell kind or a field does not break parsing.
const Count = z.number().int().nonnegative();

export const AnalyzerReport = z.object({
  schemaVersion: z.literal(1),
  analyzerVersion: z.string(),
  elapsedMs: Count,
  summary: z.object({
    filesSeen: Count,
    filesScanned: Count,
    sourceFiles: Count,
    testFiles: Count,
    testCases: Count,
    smells: Count,
    untestedModules: Count,
  }),
  languages: z.array(z.object({ name: z.string(), files: Count, codeLines: Count })),
  tests: z.object({
    byLevel: z.array(z.object({ level: z.string(), testFiles: Count, testCases: Count })),
  }),
  frameworks: z.array(z.object({ name: z.string(), ecosystem: z.string(), evidence: z.array(z.string()) })),
  tooling: z.array(z.object({ name: z.string(), category: z.string() })),
  testCommands: z.array(z.object({ command: z.string(), source: z.string() })),
  ci: z.object({
    providers: z.array(z.string()),
    runsTests: z.boolean(),
    files: z.array(
      z.object({
        provider: z.string(),
        path: z.string(),
        triggers: z.array(z.string()),
        runsTests: z.boolean(),
        uploadsCoverage: z.boolean(),
      }),
    ),
  }),
  smells: z.array(
    z.object({
      kind: z.string(),
      severity: z.string(),
      confidence: z.string(),
      auditCategory: z.string(),
      path: z.string(),
      line: Count,
      evidence: z.string(),
      message: z.string(),
    }),
  ),
  untestedModules: z.object({
    heuristic: z.boolean(),
    method: z.string(),
    total: Count,
    items: z.array(z.object({ path: z.string(), language: z.string(), codeLines: Count })),
  }),
  coverage: z.array(
    z.object({
      source: z.string().nullable(),
      format: z.string(),
      metric: z.string(),
      totals: z.object({
        linesFound: Count,
        linesHit: Count,
        linePercent: z.number().nullable(),
        branchesFound: Count.nullable(),
        branchesHit: Count.nullable(),
        branchPercent: z.number().nullable(),
      }),
      files: z.array(z.object({ path: z.string(), linesFound: Count, linesHit: Count })),
    }),
  ),
  warnings: z.array(z.string()),
});
export type AnalyzerReport = z.infer<typeof AnalyzerReport>;

/** The trimmed facts handed to the model and returned with the run result. */
export interface StaticAnalysisFacts {
  analyzer: { version: string; schemaVersion: 1; elapsedMs: number };
  summary: AnalyzerReport["summary"];
  languages: AnalyzerReport["languages"];
  testsByLevel: AnalyzerReport["tests"]["byLevel"];
  frameworks: AnalyzerReport["frameworks"];
  tooling: AnalyzerReport["tooling"];
  testCommands: AnalyzerReport["testCommands"];
  ci: AnalyzerReport["ci"];
  smells: { total: number; shown: AnalyzerReport["smells"] };
  untestedModules: { heuristic: boolean; method: string; total: number; shown: AnalyzerReport["untestedModules"]["items"] };
  coverage: {
    source: string;
    format: string;
    metric: string;
    totals: AnalyzerReport["coverage"][number]["totals"];
    leastCovered: { path: string; linesFound: number; linesHit: number; linePercent: number }[];
  }[];
  warnings: string[];
}

export type StaticAnalysisOutcome =
  | { status: "ok"; facts: StaticAnalysisFacts }
  | { status: "unavailable"; reason: string }
  | { status: "failed"; reason: string };

export interface StaticAnalysisRequest {
  /** Absolute path of the checked-out repository. The analyzer reads nothing else. */
  workspaceDir: string;
  /** Text of an lcov, Cobertura, JaCoCo, Go or Istanbul report supplied by the caller. */
  coverageReport?: string;
  signal?: AbortSignal;
}

export interface StaticAnalyzer {
  analyze(request: StaticAnalysisRequest): Promise<StaticAnalysisOutcome>;
}

export type BinaryResolution = { found: true; path: string } | { found: false; reason: string };

export interface ResolveOptions {
  env?: NodeJS.ProcessEnv;
  repoRoot?: string;
  platform?: NodeJS.Platform;
  isFile?: (file: string) => boolean;
}

/**
 * Finds the `qa-analyze` binary: `QA_ANALYZE_BIN` when set, else a release
 * then a debug build under the monorepo's `target/`. An explicit
 * `QA_ANALYZE_BIN` that does not exist is reported, not silently replaced.
 */
export function resolveAnalyzerBinary(options: ResolveOptions = {}): BinaryResolution {
  const env = options.env ?? process.env;
  const repoRoot = options.repoRoot ?? REPO_ROOT;
  const isFile = options.isFile ?? isRegularFile;
  const name = (options.platform ?? process.platform) === "win32" ? "qa-analyze.exe" : "qa-analyze";

  const configured = env.QA_ANALYZE_BIN?.trim();
  if (configured !== undefined && configured !== "") {
    const resolved = path.resolve(configured);
    return isFile(resolved)
      ? { found: true, path: resolved }
      : { found: false, reason: `QA_ANALYZE_BIN points to ${resolved}, which does not exist` };
  }

  for (const profile of ["release", "debug"]) {
    const candidate = path.join(repoRoot, "target", profile, name);
    if (isFile(candidate)) {
      return { found: true, path: candidate };
    }
  }
  return {
    found: false,
    reason: "qa-analyze not found; set QA_ANALYZE_BIN or run `cargo build -p qa-hub-repo-analyzer --release`",
  };
}

function isRegularFile(file: string): boolean {
  return existsSync(file) && statSync(file).isFile();
}

export interface StaticAnalyzerOptions extends ResolveOptions {
  timeoutMs?: number;
  maxOutputBytes?: number;
  maxCoverageBytes?: number;
  /** Seam for tests. */
  exec?: typeof spawnCapped;
}

/** Runs `qa-analyze` on a workspace. Never throws: failures become an outcome. */
export function createStaticAnalyzer(options: StaticAnalyzerOptions = {}): StaticAnalyzer {
  const exec = options.exec ?? spawnCapped;
  const timeoutMs = options.timeoutMs ?? ANALYZER_LIMITS.timeoutMs;
  const maxOutputBytes = options.maxOutputBytes ?? ANALYZER_LIMITS.maxOutputBytes;
  const maxCoverageBytes = options.maxCoverageBytes ?? ANALYZER_LIMITS.maxCoverageBytes;

  const run = async (binary: string, workspaceDir: string, coverageFile: string | undefined, signal?: AbortSignal) => {
    const args = [workspaceDir, "--json", "--compact", "--max-untested", String(ANALYZER_LIMITS.maxUntested)];
    if (coverageFile !== undefined) {
      args.push("--coverage", coverageFile);
    }
    const stdout = await exec(binary, args, {
      cwd: workspaceDir,
      timeoutMs,
      maxOutputBytes,
      ...(signal === undefined ? {} : { signal }),
    });
    let json: unknown;
    try {
      json = JSON.parse(stdout);
    } catch {
      throw new AnalyzerOutputError("qa-analyze did not print JSON");
    }
    const report = AnalyzerReport.safeParse(json);
    if (!report.success) {
      throw new AnalyzerOutputError(`unexpected qa-analyze output: ${z.prettifyError(report.error)}`);
    }
    return report.data;
  };

  return {
    async analyze({ workspaceDir, coverageReport, signal }) {
      const binary = resolveAnalyzerBinary(options);
      if (!binary.found) {
        return { status: "unavailable", reason: binary.reason };
      }
      if (!path.isAbsolute(workspaceDir)) {
        return { status: "failed", reason: "workspace path must be absolute" };
      }

      const warnings: string[] = [];
      let scratch: string | undefined;
      let coverageFile: string | undefined;
      if (coverageReport !== undefined) {
        if (Buffer.byteLength(coverageReport) > maxCoverageBytes) {
          warnings.push(`the coverage report was ignored: it is larger than ${maxCoverageBytes} bytes`);
        } else {
          // Written outside the workspace, so the repository can neither
          // supply nor see it, and removed afterwards.
          scratch = await mkdtemp(path.join(tmpdir(), "qa-hub-coverage-"));
          coverageFile = path.join(scratch, "coverage-report");
          if (isInside(workspaceDir, coverageFile)) {
            await rm(scratch, { recursive: true, force: true });
            return { status: "failed", reason: "the coverage report would be written inside the workspace" };
          }
          await writeFile(coverageFile, coverageReport, { mode: 0o600 });
        }
      }

      try {
        let report: AnalyzerReport;
        try {
          report = await run(binary.path, workspaceDir, coverageFile, signal);
        } catch (error) {
          // An unparseable uploaded report fails the whole analysis (exit 1),
          // so retry without it rather than lose the rest of the facts.
          if (coverageFile === undefined || !(error instanceof SpawnError) || error.failure.reason !== "exit_code") {
            throw error;
          }
          warnings.push(`the coverage report could not be parsed: ${lastLine(error.failure.stderr, coverageFile)}`);
          report = await run(binary.path, workspaceDir, undefined, signal);
        }
        const facts = summarizeReport(report, { uploadedCoverageFile: coverageFile });
        facts.warnings = [...warnings, ...facts.warnings].slice(0, PROMPT_LIMITS.warnings);
        return { status: "ok", facts };
      } catch (error) {
        return { status: "failed", reason: describeFailure(error) };
      } finally {
        if (scratch !== undefined) {
          await rm(scratch, { recursive: true, force: true });
        }
      }
    },
  };
}

class AnalyzerOutputError extends Error {
  override name = "AnalyzerOutputError";
}

function describeFailure(error: unknown): string {
  if (error instanceof SpawnError) {
    return error.failure.reason === "exit_code"
      ? `${error.message}: ${error.failure.stderr.split(/\r?\n/)[0] ?? ""}`.trim()
      : error.message;
  }
  return error instanceof Error ? error.message : String(error);
}

/** The analyzer's message, with the scratch path replaced by a label. */
function lastLine(stderr: string, coverageFile: string): string {
  const line = stderr.split(/\r?\n/).filter((text) => text.trim() !== "").pop() ?? "unknown error";
  return line.replaceAll(coverageFile, "<coverage report>").slice(0, 300);
}

const SEVERITY_ORDER: Record<string, number> = { high: 0, medium: 1, low: 2 };
const rank = (value: string) => SEVERITY_ORDER[value] ?? 3;

/**
 * Trims a report to what a model needs: totals, stack, CI, the most severe
 * smells and the largest untested modules, and coverage totals with the
 * least-covered files. Keeps the prompt small on large repositories.
 */
export function summarizeReport(
  report: AnalyzerReport,
  { uploadedCoverageFile }: { uploadedCoverageFile?: string | undefined } = {},
): StaticAnalysisFacts {
  const smells = [...report.smells].sort(
    (a, b) =>
      rank(a.severity) - rank(b.severity) ||
      rank(a.confidence) - rank(b.confidence) ||
      a.path.localeCompare(b.path) ||
      a.line - b.line,
  );

  return {
    analyzer: { version: report.analyzerVersion, schemaVersion: report.schemaVersion, elapsedMs: report.elapsedMs },
    summary: report.summary,
    languages: report.languages,
    testsByLevel: report.tests.byLevel,
    frameworks: report.frameworks.map((framework) => ({
      ...framework,
      evidence: framework.evidence.slice(0, PROMPT_LIMITS.evidence),
    })),
    tooling: report.tooling,
    testCommands: report.testCommands,
    ci: report.ci,
    smells: { total: report.smells.length, shown: smells.slice(0, PROMPT_LIMITS.smells) },
    untestedModules: {
      heuristic: report.untestedModules.heuristic,
      method: report.untestedModules.method,
      total: report.untestedModules.total,
      shown: report.untestedModules.items.slice(0, PROMPT_LIMITS.untestedModules),
    },
    coverage: report.coverage.map((coverage) => ({
      source:
        coverage.source === null
          ? "unknown"
          : uploadedCoverageFile !== undefined && path.resolve(coverage.source) === path.resolve(uploadedCoverageFile)
            ? "uploaded coverage report"
            : coverage.source,
      format: coverage.format,
      metric: coverage.metric,
      totals: coverage.totals,
      leastCovered: coverage.files
        .filter((file) => file.linesFound > 0)
        .map((file) => ({
          path: file.path,
          linesFound: file.linesFound,
          linesHit: file.linesHit,
          linePercent: Math.round((file.linesHit / file.linesFound) * 10_000) / 100,
        }))
        .sort((a, b) => a.linePercent - b.linePercent || b.linesFound - a.linesFound || a.path.localeCompare(b.path))
        .slice(0, PROMPT_LIMITS.leastCoveredFiles),
    })),
    warnings: report.warnings.slice(0, PROMPT_LIMITS.warnings),
  };
}
