const CASE_KEY = /^([A-Z][A-Z0-9]*)-T([1-9][0-9]*)$/;

/**
 * The project key of a case key: `CHK` for `CHK-T12`. `null` for anything
 * that is not a case key. Lowercase input is accepted, as people type URLs.
 */
export function projectKeyOf(caseKey: string): string | null {
  const match = CASE_KEY.exec(caseKey.trim().toUpperCase());
  return match?.[1] ?? null;
}

/** The address of a case's page. */
export function casePath(caseKey: string): `/tests/cases/${string}` {
  return `/tests/cases/${encodeURIComponent(caseKey)}`;
}
