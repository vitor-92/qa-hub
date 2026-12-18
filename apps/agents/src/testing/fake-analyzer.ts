import { readFileSync } from "node:fs";
import path from "node:path";

import {
  AnalyzerReport,
  summarizeReport,
  type StaticAnalysisFacts,
  type StaticAnalysisOutcome,
  type StaticAnalysisRequest,
  type StaticAnalyzer,
} from "../analysis/static-analysis.ts";

/** Facts from the recorded `qa-analyze` run on the tiny-shop fixture. */
export function tinyShopFacts(): StaticAnalysisFacts {
  const file = path.resolve(import.meta.dirname, "../../evals/fixtures/analyzer/tiny-shop.qa-analyze.json");
  return summarizeReport(AnalyzerReport.parse(JSON.parse(readFileSync(file, "utf8"))));
}

/** An analyzer that returns a fixed outcome and records what it was asked. */
export class FakeAnalyzer implements StaticAnalyzer {
  readonly requests: StaticAnalysisRequest[] = [];

  constructor(private readonly outcome: StaticAnalysisOutcome = { status: "ok", facts: tinyShopFacts() }) {}

  analyze(request: StaticAnalysisRequest): Promise<StaticAnalysisOutcome> {
    this.requests.push(request);
    return Promise.resolve(this.outcome);
  }
}
