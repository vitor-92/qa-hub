import { existsSync, readFileSync } from "node:fs";
import path from "node:path";

import { describe, expect, it } from "vitest";

import { isInside } from "../providers/workspace-guard.ts";
import { SpawnError, type spawnCapped } from "./spawn-capped.ts";
import {
  AnalyzerReport,
  PROMPT_LIMITS,
  REPO_ROOT,
  createStaticAnalyzer,
  resolveAnalyzerBinary,
  summarizeReport,
} from "./static-analysis.ts";

const FIXTURES = path.resolve(import.meta.dirname, "../../evals/fixtures");
const TINY_SHOP = path.join(FIXTURES, "repos", "tiny-shop");
/** Recorded with `qa-analyze apps/agents/evals/fixtures/repos/tiny-shop --json` (release build). */
const RECORDED = readFileSync(path.join(FIXTURES, "analyzer", "tiny-shop.qa-analyze.json"), "utf8");

const recordedReport = () => AnalyzerReport.parse(JSON.parse(RECORDED));

/** Pretends a binary exists at every path in `files`. */
const onDisk =
  (...files: string[]) =>
  (file: string) =>
    files.includes(file);

describe("resolveAnalyzerBinary", () => {
  const repoRoot = path.resolve("/repo");
  const release = path.join(repoRoot, "target", "release", "qa-analyze");
  const debug = path.join(repoRoot, "target", "debug", "qa-analyze");

  it("uses QA_ANALYZE_BIN when it exists", () => {
    const bin = path.resolve("/opt/qa-analyze");
    expect(
      resolveAnalyzerBinary({ env: { QA_ANALYZE_BIN: bin }, repoRoot, platform: "linux", isFile: onDisk(bin, release) }),
    ).toEqual({ found: true, path: bin });
  });

  it("reports a QA_ANALYZE_BIN that does not exist instead of falling back", () => {
    const result = resolveAnalyzerBinary({
      env: { QA_ANALYZE_BIN: "/missing/qa-analyze" },
      repoRoot,
      platform: "linux",
      isFile: onDisk(release),
    });
    expect(result).toMatchObject({ found: false, reason: expect.stringContaining("QA_ANALYZE_BIN") as unknown });
  });

  it("prefers a release build to a debug build", () => {
    expect(resolveAnalyzerBinary({ env: {}, repoRoot, platform: "linux", isFile: onDisk(release, debug) })).toEqual({
      found: true,
      path: release,
    });
    expect(resolveAnalyzerBinary({ env: {}, repoRoot, platform: "linux", isFile: onDisk(debug) })).toEqual({
      found: true,
      path: debug,
    });
  });

  it("looks for qa-analyze.exe on Windows", () => {
    const exe = path.join(repoRoot, "target", "release", "qa-analyze.exe");
    expect(resolveAnalyzerBinary({ env: {}, repoRoot, platform: "win32", isFile: onDisk(exe) })).toEqual({
      found: true,
      path: exe,
    });
    expect(resolveAnalyzerBinary({ env: {}, repoRoot, platform: "win32", isFile: onDisk(release) }).found).toBe(false);
  });

  it("says how to build it when nothing is found", () => {
    const result = resolveAnalyzerBinary({ env: {}, repoRoot, platform: "linux", isFile: () => false });
    expect(result).toMatchObject({ found: false, reason: expect.stringContaining("cargo build") as unknown });
  });

  it("looks under the Cargo workspace's target directory by default", () => {
    // cargo writes target/ next to the workspace Cargo.toml.
    expect(existsSync(path.join(REPO_ROOT, "Cargo.toml"))).toBe(true);
    expect(existsSync(path.join(REPO_ROOT, "crates", "repo-analyzer", "Cargo.toml"))).toBe(true);

    const seen: string[] = [];
    resolveAnalyzerBinary({ env: {}, platform: "linux", isFile: (file) => (seen.push(file), false) });
    expect(seen).toEqual([
      path.join(REPO_ROOT, "target", "release", "qa-analyze"),
      path.join(REPO_ROOT, "target", "debug", "qa-analyze"),
    ]);
  });
});

describe("AnalyzerReport", () => {
  it("parses recorded qa-analyze output", () => {
    const report = recordedReport();
    expect(report.summary).toMatchObject({ testFiles: 2, testCases: 6, smells: 3, untestedModules: 1 });
    expect(report.untestedModules.items.map((item) => item.path)).toEqual(["src/refunds.js"]);
  });

  it("tolerates fields and enum values it does not know", () => {
    const json = JSON.parse(RECORDED) as { smells: Record<string, unknown>[]; futureField?: unknown };
    json.futureField = { anything: true };
    json.smells.push({ ...json.smells[0], kind: "aNewSmellKind", extra: 1 });
    expect(AnalyzerReport.safeParse(json).success).toBe(true);
  });

  it("rejects another schema version", () => {
    expect(AnalyzerReport.safeParse({ ...JSON.parse(RECORDED), schemaVersion: 2 }).success).toBe(false);
  });
});

describe("summarizeReport", () => {
  it("orders smells by severity and keeps the facts the model needs", () => {
    const facts = summarizeReport(recordedReport());
    expect(facts.smells.shown.map((smell) => smell.kind)).toEqual(["emptyCatch", "fixedWait", "noAssertion"]);
    expect(facts.frameworks.map((framework) => framework.name)).toEqual(["node:test"]);
    expect(facts.testCommands[0]?.command).toBe("node --test test/");
    expect(facts.ci.runsTests).toBe(false);
    expect(facts.untestedModules).toMatchObject({ heuristic: true, total: 1 });
    expect(JSON.stringify(facts)).not.toContain('"files":[{"path":"test/cart.test.js"'); // per-file test list is dropped
  });

  it("caps smells and untested modules, keeping the totals", () => {
    const report = recordedReport();
    const smell = report.smells[0];
    const module = report.untestedModules.items[0];
    if (smell === undefined || module === undefined) throw new Error("fixture changed");
    report.smells = Array.from({ length: 80 }, (_, line) => ({ ...smell, line }));
    report.untestedModules.items = Array.from({ length: 50 }, (_, i) => ({ ...module, path: `src/m${i}.js` }));
    report.untestedModules.total = 120;

    const facts = summarizeReport(report);
    expect(facts.smells).toMatchObject({ total: 80 });
    expect(facts.smells.shown).toHaveLength(PROMPT_LIMITS.smells);
    expect(facts.untestedModules.shown).toHaveLength(PROMPT_LIMITS.untestedModules);
    expect(facts.untestedModules.total).toBe(120);
  });

  it("lists the least covered files and labels an uploaded report", () => {
    const report = recordedReport();
    const upload = path.resolve("/tmp/qa-hub-coverage-x/coverage-report");
    report.coverage = [
      {
        source: upload,
        format: "lcov",
        metric: "lines",
        totals: { linesFound: 30, linesHit: 20, linePercent: 66.67, branchesFound: null, branchesHit: null, branchPercent: null },
        files: [
          { path: "src/cart.js", linesFound: 10, linesHit: 10 },
          { path: "src/refunds.js", linesFound: 8, linesHit: 0 },
          { path: "src/discounts.js", linesFound: 12, linesHit: 10 },
        ],
      },
    ];
    const [coverage] = summarizeReport(report, { uploadedCoverageFile: upload }).coverage;
    expect(coverage?.source).toBe("uploaded coverage report");
    expect(coverage?.leastCovered.map((file) => [file.path, file.linePercent])).toEqual([
      ["src/refunds.js", 0],
      ["src/discounts.js", 83.33],
      ["src/cart.js", 100],
    ]);
  });
});

describe("createStaticAnalyzer", () => {
  const binary = path.resolve("/bin/qa-analyze");
  const found = { env: { QA_ANALYZE_BIN: binary }, isFile: onDisk(binary) };

  function fakeExec(answer: (args: readonly string[]) => string | Error) {
    const calls: { command: string; args: readonly string[]; cwd: string; coverage?: string }[] = [];
    const exec: typeof spawnCapped = (command, args, options) => {
      const coverageAt = args.indexOf("--coverage");
      const coverageFile = coverageAt === -1 ? undefined : args[coverageAt + 1];
      calls.push({
        command,
        args,
        cwd: options.cwd,
        ...(coverageFile === undefined ? {} : { coverage: coverageFile }),
      });
      const result = answer(args);
      return result instanceof Error ? Promise.reject(result) : Promise.resolve(result);
    };
    return { exec, calls };
  }

  it("spawns the binary on the workspace with JSON output and returns the facts", async () => {
    const { exec, calls } = fakeExec(() => RECORDED);
    const outcome = await createStaticAnalyzer({ ...found, exec }).analyze({ workspaceDir: TINY_SHOP });

    expect(outcome.status).toBe("ok");
    expect(calls).toHaveLength(1);
    expect(calls[0]?.command).toBe(binary);
    expect(calls[0]?.cwd).toBe(TINY_SHOP);
    expect(calls[0]?.args.slice(0, 3)).toEqual([TINY_SHOP, "--json", "--compact"]);
  });

  it("is unavailable, not failed, when the binary is missing", async () => {
    const { exec, calls } = fakeExec(() => RECORDED);
    const outcome = await createStaticAnalyzer({ env: {}, isFile: () => false, exec }).analyze({ workspaceDir: TINY_SHOP });
    expect(outcome).toMatchObject({ status: "unavailable" });
    expect(calls).toHaveLength(0);
  });

  it("turns a timeout into a failed outcome instead of throwing", async () => {
    const { exec } = fakeExec(() => new SpawnError({ reason: "timeout", message: "qa-analyze did not finish within 60000 ms" }));
    const outcome = await createStaticAnalyzer({ ...found, exec }).analyze({ workspaceDir: TINY_SHOP });
    expect(outcome).toEqual({ status: "failed", reason: "qa-analyze did not finish within 60000 ms" });
  });

  it("fails on output that is not the analyzer's JSON", async () => {
    const { exec } = fakeExec(() => "not json");
    expect(await createStaticAnalyzer({ ...found, exec }).analyze({ workspaceDir: TINY_SHOP })).toMatchObject({
      status: "failed",
    });
    const { exec: wrongShape } = fakeExec(() => JSON.stringify({ schemaVersion: 1 }));
    expect(
      await createStaticAnalyzer({ ...found, exec: wrongShape }).analyze({ workspaceDir: TINY_SHOP }),
    ).toMatchObject({ status: "failed", reason: expect.stringContaining("unexpected qa-analyze output") as unknown });
  });

  it("writes a coverage report to a temp file outside the workspace and removes it", async () => {
    let seen = "";
    const { exec, calls } = fakeExec((args) => {
      seen = readFileSync(args[args.indexOf("--coverage") + 1] ?? "", "utf8");
      return RECORDED;
    });
    const lcov = "TN:\nSF:src/cart.js\nDA:1,1\nend_of_record\n";

    await createStaticAnalyzer({ ...found, exec }).analyze({ workspaceDir: TINY_SHOP, coverageReport: lcov });

    const file = calls[0]?.coverage ?? "";
    expect(seen).toBe(lcov);
    expect(isInside(TINY_SHOP, file)).toBe(false);
    expect(existsSync(file)).toBe(false);
  });

  it("retries without a coverage report the analyzer cannot parse", async () => {
    const { exec, calls } = fakeExec((args) =>
      args.includes("--coverage")
        ? new SpawnError({
            reason: "exit_code",
            message: "qa-analyze exited with 1",
            exitCode: 1,
            stderr: "qa-analyze: coverage report x: unrecognized coverage format",
          })
        : RECORDED,
    );
    const outcome = await createStaticAnalyzer({ ...found, exec }).analyze({ workspaceDir: TINY_SHOP, coverageReport: "garbage" });

    expect(calls).toHaveLength(2);
    expect(outcome.status).toBe("ok");
    if (outcome.status === "ok") {
      expect(outcome.facts.warnings[0]).toContain("coverage report could not be parsed");
    }
  });

  it("ignores a coverage report above the size cap", async () => {
    const { exec, calls } = fakeExec(() => RECORDED);
    const outcome = await createStaticAnalyzer({ ...found, exec, maxCoverageBytes: 10 }).analyze({
      workspaceDir: TINY_SHOP,
      coverageReport: "TN:\nSF:src/cart.js\nend_of_record\n",
    });
    expect(calls[0]?.coverage).toBeUndefined();
    expect(outcome.status === "ok" && outcome.facts.warnings[0]).toContain("larger than 10 bytes");
  });
});

const real = resolveAnalyzerBinary();

describe.skipIf(!real.found)("qa-analyze binary (built locally)", () => {
  it("finds the planted problems of tiny-shop", async () => {
    const outcome = await createStaticAnalyzer().analyze({ workspaceDir: TINY_SHOP });
    expect(outcome.status).toBe("ok");
    if (outcome.status !== "ok") return;
    expect(outcome.facts.untestedModules.shown.map((module) => module.path)).toEqual(["src/refunds.js"]);
    expect(outcome.facts.smells.shown.map((smell) => `${smell.kind} ${smell.path}:${smell.line}`)).toEqual([
      "emptyCatch test/cart.test.js:33",
      "fixedWait test/cart.test.js:25",
      "noAssertion test/cart.test.js:29",
    ]);
  });

  it("reads an uploaded lcov report", async () => {
    const lcov = ["TN:", "SF:src/refunds.js", "DA:9,1", "DA:10,0", "DA:11,0", "DA:14,0", "LF:4", "LH:1", "end_of_record", ""].join("\n");
    const outcome = await createStaticAnalyzer().analyze({ workspaceDir: TINY_SHOP, coverageReport: lcov });
    expect(outcome.status).toBe("ok");
    if (outcome.status !== "ok") return;
    expect(outcome.facts.coverage[0]).toMatchObject({
      source: "uploaded coverage report",
      format: "lcov",
      totals: { linesFound: 4, linesHit: 1, linePercent: 25 },
    });
  });

  it("keeps the rest of the facts when the uploaded report is garbage", async () => {
    const outcome = await createStaticAnalyzer().analyze({ workspaceDir: TINY_SHOP, coverageReport: "not a coverage report" });
    expect(outcome.status).toBe("ok");
    if (outcome.status !== "ok") return;
    expect(outcome.facts.summary.testFiles).toBe(2);
    expect(outcome.facts.warnings[0]).toContain("coverage report could not be parsed");
    expect(outcome.facts.warnings[0]).not.toContain("qa-hub-coverage-");
  });
});
