import type { DocKind, DocumentSync } from "@/lib/api/documents";
import { DOCUMENT_KINDS } from "@/lib/api/documents";

/** The list's filters, as they appear in the address. */
export interface DocsFilter {
  kinds: DocKind[];
  projectId: string | null;
}

function isKind(value: string): value is DocKind {
  return (DOCUMENT_KINDS as readonly string[]).includes(value);
}

/** Reads `?kind=test_plan,test_strategy&project=<id>`, ignoring anything unknown. */
export function parseDocsFilter(params: Record<string, string | string[] | undefined>): DocsFilter {
  const raw = params.kind;
  const values = (Array.isArray(raw) ? raw : raw ? [raw] : []).flatMap((value) => value.split(","));
  const kinds = [...new Set(values.map((value) => value.trim()).filter(isKind))];
  const project = typeof params.project === "string" && /^[0-9a-f-]{36}$/i.test(params.project) ? params.project : null;
  return { kinds, projectId: project };
}

/** Where to see a document. */
export function documentHref(documentId: string): `/docs/${string}` {
  return `/docs/${encodeURIComponent(documentId)}`;
}

/** What the sync line says about a document's Confluence page. */
export type SyncSummary =
  | { kind: "not_published" }
  | { kind: "published" | "outdated"; version: number | null; at: string | null; url: string | null };

export function summarizeSync(sync: DocumentSync): SyncSummary {
  if (sync.state === "not_published") {
    return { kind: "not_published" };
  }
  return {
    kind: sync.state,
    version: sync.published_version ?? null,
    at: sync.published_at ?? null,
    url: sync.page_url ?? null,
  };
}

/** Why a document can't be published yet, or null when it can. */
export type PublishBlocker = "notConnected" | "needsProject" | "notConfigured";

export function publishBlocker(input: {
  connected: boolean;
  projectId: string | null;
  confluenceReadyProjects: ReadonlySet<string>;
}): PublishBlocker | null {
  if (!input.connected) {
    return "notConnected";
  }
  if (!input.projectId) {
    return "needsProject";
  }
  return input.confluenceReadyProjects.has(input.projectId) ? null : "notConfigured";
}
