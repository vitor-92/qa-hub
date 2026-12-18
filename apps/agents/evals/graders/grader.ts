/**
 * Deterministic graders for agent output. Each check is a named, binary
 * assertion about one property a good answer must have, so a score is
 * explainable ("missed the refund module") instead of a vibe. Model-graded
 * rubrics can be added later for qualities a rule cannot judge.
 */
export interface Check {
  name: string;
  passed: boolean;
  detail?: string;
}

export interface Grade {
  checks: Check[];
  score: number;
}

export function grade(checks: Check[]): Grade {
  const passed = checks.filter((check) => check.passed).length;
  return { checks, score: checks.length === 0 ? 0 : passed / checks.length };
}

export function check(name: string, passed: boolean, detail?: string): Check {
  return detail === undefined ? { name, passed } : { name, passed, detail };
}

/** Lowercased JSON of the whole output, for "is this mentioned anywhere" checks. */
export function haystack(output: unknown): string {
  return JSON.stringify(output).toLowerCase();
}
