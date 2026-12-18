/**
 * Document endpoints (Docs), called from the browser. Server components
 * load documents through `./integrations-server`.
 */
import type { Schemas } from "@qa-hub/api-client";

import { request } from "./http";

export type Document = Schemas["Document"];
export type DocumentSummary = Schemas["DocumentSummary"];
export type DocumentKind = Schemas["DocumentKind"];
export type DocumentSource = Schemas["DocumentSource"];
export type DocumentSync = Schemas["DocumentSync"];
export type SyncState = Schemas["SyncState"];
export type CreateDocumentInput = Schemas["CreateDocumentRequest"];
export type UpdateDocumentInput = Schemas["UpdateDocumentRequest"];
export type DocumentFromMarkdownInput = Schemas["DocumentFromMarkdownRequest"];

export const DOCUMENT_KINDS: readonly DocumentKind[] = ["test_plan", "test_strategy", "release_test_report", "other"];

/** Same-origin prefix that Next.js rewrites to the API (see `next.config.ts`). */
const BROWSER_BASE_URL = "/api";

function documentsPath(workspaceId: string): string {
  return `/v1/workspaces/${encodeURIComponent(workspaceId)}/documents`;
}

export function documentsApi(workspaceId: string) {
  const root = documentsPath(workspaceId);
  const one = (documentId: string) => `${root}/${encodeURIComponent(documentId)}`;

  return {
    get(documentId: string): Promise<Document> {
      return request<Document>(BROWSER_BASE_URL, one(documentId));
    },

    create(input: CreateDocumentInput): Promise<Document> {
      return request<Document>(BROWSER_BASE_URL, root, { method: "POST", body: input });
    },

    /** A release test report built from a cycle's report, as Markdown. */
    fromCycleReport(projectId: string, cycleId: string): Promise<Document> {
      return request<Document>(BROWSER_BASE_URL, `${root}/from-cycle-report`, {
        method: "POST",
        body: { project_id: projectId, cycle_id: cycleId },
      });
    },

    /**
     * Saves changes. `version` is the one the editor loaded; the API answers
     * 409 `version_conflict` when someone saved in between.
     */
    update(documentId: string, input: UpdateDocumentInput): Promise<Document> {
      return request<Document>(BROWSER_BASE_URL, one(documentId), { method: "PATCH", body: input });
    },

    delete(documentId: string): Promise<void> {
      return request<void>(BROWSER_BASE_URL, one(documentId), { method: "DELETE" });
    },

    /**
     * Creates or updates the Confluence page. Answers 409 `confluence_conflict`
     * when the page changed in Confluence since the last publish, unless `force`.
     */
    publish(documentId: string, force = false): Promise<Document> {
      return request<Document>(BROWSER_BASE_URL, `${one(documentId)}/publish`, { method: "POST", body: { force } });
    },
  };
}

/**
 * Saves Markdown written elsewhere, such as an AI Studio result, as a new
 * document. Without a title the first heading is used. Pass the agent run id
 * as `source_run_id` so the document records where it came from.
 */
export function createDocumentFromMarkdown(workspaceId: string, input: DocumentFromMarkdownInput): Promise<Document> {
  return request<Document>(BROWSER_BASE_URL, `${documentsPath(workspaceId)}/from-markdown`, {
    method: "POST",
    body: input,
  });
}

export type DocumentsApi = ReturnType<typeof documentsApi>;
