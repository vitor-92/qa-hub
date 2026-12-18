import type { Metadata } from "next";
import { notFound } from "next/navigation";

import { DocumentEditor } from "@/features/docs/document-editor";
import { WorkspaceUnavailable } from "@/features/settings/workspace-unavailable";
import { ApiError } from "@/lib/api";
import { fetchDocument, fetchIntegrationsOrNull } from "@/lib/api/integrations-server";
import { loadActiveProject } from "@/lib/project/server";

async function load(documentId: string) {
  const active = await loadActiveProject();
  if (active.status === "none" || active.status === "unavailable") {
    return { active, document: null } as const;
  }
  const { workspace } = active;
  try {
    const document = await fetchDocument(workspace.sessionToken, workspace.detail.workspace.id, documentId);
    return { active, document } as const;
  } catch (error) {
    if (error instanceof ApiError && (error.status === 404 || error.status === 400)) {
      notFound();
    }
    throw error;
  }
}

export async function generateMetadata({ params }: PageProps<"/docs/[documentId]">): Promise<Metadata> {
  const { document } = await load((await params).documentId);
  return { title: document?.title };
}

export default async function DocumentPage({ params }: PageProps<"/docs/[documentId]">) {
  const { active, document } = await load((await params).documentId);
  if (active.status === "none" || active.status === "unavailable") {
    return <WorkspaceUnavailable status={active.status} />;
  }
  if (!document) {
    notFound();
  }

  const { workspace, projects } = active;
  const workspaceId = workspace.detail.workspace.id;
  const integrations = await fetchIntegrationsOrNull(workspace.sessionToken, workspaceId);

  return (
    <DocumentEditor
      key={document.id}
      workspaceId={workspaceId}
      document={document}
      projects={projects
        .filter((project) => project.archived_at == null || project.id === document.project?.id)
        .map(({ id, key, name }) => ({ id, key, name }))}
      connected={Boolean(integrations?.atlassian)}
      confluenceReadyProjects={(integrations?.projects ?? [])
        .filter((project) => project.confluence_ready)
        .map((project) => project.project_id)}
      canWrite={workspace.detail.permissions.includes("write_tests")}
      renderedAt={new Date().getTime()}
    />
  );
}
