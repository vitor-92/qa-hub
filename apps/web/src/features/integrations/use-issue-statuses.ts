"use client";

import { useEffect, useState } from "react";

import { integrationsApi, type JiraIssueStatus } from "@/lib/api/integrations";

import { indexStatuses, type StatusIndex } from "./jira-status";

/**
 * Live statuses of the given Jira keys. Starts from what the server already
 * loaded and asks the API for keys added later, such as a bug just filed.
 * Keys Jira can't answer for stay without a status and show as plain keys.
 */
export function useIssueStatuses(
  workspaceId: string,
  initial: readonly JiraIssueStatus[] | undefined,
  keys: readonly string[],
  enabled: boolean,
): StatusIndex {
  const [known, setKnown] = useState<StatusIndex>(() => indexStatuses(initial));
  const missing = keys.filter((key) => !known.has(key)).join(",");

  useEffect(() => {
    if (!enabled || !missing) {
      return;
    }
    let cancelled = false;
    integrationsApi(workspaceId)
      .issueStatuses(missing.split(","))
      .then((found) => {
        if (cancelled) {
          return;
        }
        setKnown((previous) => {
          const next = new Map(previous);
          for (const status of found) {
            next.set(status.key.toUpperCase(), status);
          }
          return next;
        });
      })
      .catch(() => {
        // Statuses are a nicety: the keys stay as plain links.
      });
    return () => {
      cancelled = true;
    };
  }, [enabled, missing, workspaceId]);

  return known;
}
