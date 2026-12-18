import type { Metadata } from "next";
import Link from "next/link";
import { FileText } from "lucide-react";
import { getFormatter, getTranslations } from "next-intl/server";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { EmptyState } from "@/components/ui/empty-state";
import { PageHeader } from "@/components/ui/page-header";
import { documentHref, parseDocsFilter } from "@/features/docs/docs";
import { NewDocumentButton } from "@/features/docs/new-document-button";
import { SyncStatus } from "@/features/docs/sync-status";
import { WorkspaceUnavailable } from "@/features/settings/workspace-unavailable";
import { DOCUMENT_KINDS } from "@/lib/api/documents";
import { fetchDocuments } from "@/lib/api/integrations-server";
import { loadActiveProject } from "@/lib/project/server";

export async function generateMetadata(): Promise<Metadata> {
  const t = await getTranslations("docs");
  return { title: t("title"), description: t("description") };
}

const selectClass =
  "rounded-lg border border-line-strong bg-canvas px-3 py-2 text-sm text-fg transition-colors hover:border-fg-subtle";

export default async function DocsPage({ searchParams }: PageProps<"/docs">) {
  const t = await getTranslations("docs");
  const format = await getFormatter();
  const active = await loadActiveProject();

  if (active.status === "none" || active.status === "unavailable") {
    return (
      <>
        <PageHeader title={t("title")} description={t("description")} />
        <WorkspaceUnavailable status={active.status} />
      </>
    );
  }

  const { workspace, projects } = active;
  const workspaceId = workspace.detail.workspace.id;
  const filter = parseDocsFilter(await searchParams);
  const documents = await fetchDocuments(workspace.sessionToken, workspaceId, {
    kinds: filter.kinds,
    projectId: filter.projectId ?? undefined,
  });
  const canWrite = workspace.detail.permissions.includes("write_tests");
  const openProjects = projects
    .filter((project) => project.archived_at == null)
    .map(({ id, key, name }) => ({ id, key, name }));
  const filtered = filter.kinds.length > 0 || filter.projectId !== null;
  const now = new Date().getTime();

  return (
    <>
      <PageHeader
        title={t("title")}
        description={t("description")}
        actions={
          canWrite ? (
            <NewDocumentButton
              workspaceId={workspaceId}
              projects={openProjects}
              defaultProjectId={active.status === "ready" ? active.project.id : null}
            />
          ) : null
        }
      />

      <form method="get" aria-label={t("filters.label")} className="mb-6 flex flex-wrap items-end gap-3">
        <label className="flex flex-col gap-1.5 text-sm font-medium text-fg">
          {t("filters.kind")}
          <select name="kind" defaultValue={filter.kinds[0] ?? ""} className={selectClass}>
            <option value="">{t("filters.allKinds")}</option>
            {DOCUMENT_KINDS.map((kind) => (
              <option key={kind} value={kind}>
                {t(`kinds.${kind}`)}
              </option>
            ))}
          </select>
        </label>
        <label className="flex flex-col gap-1.5 text-sm font-medium text-fg">
          {t("filters.project")}
          <select name="project" defaultValue={filter.projectId ?? ""} className={selectClass}>
            <option value="">{t("filters.allProjects")}</option>
            {projects.map((project) => (
              <option key={project.id} value={project.id}>
                {project.key} – {project.name}
              </option>
            ))}
          </select>
        </label>
        <Button type="submit" variant="secondary">
          {t("filters.apply")}
        </Button>
        {filtered ? (
          <Link href="/docs" className="py-2 text-sm text-accent hover:underline">
            {t("filters.clear")}
          </Link>
        ) : null}
      </form>

      {documents.length === 0 ? (
        filtered ? (
          <p className="text-sm text-fg-muted">{t("list.emptyFiltered")}</p>
        ) : (
          <EmptyState icon={FileText} title={t("list.emptyTitle")} body={t("list.emptyBody")} />
        )
      ) : (
        <div className="overflow-x-auto rounded-xl border border-line">
          <table className="w-full min-w-[44rem] text-left text-sm">
            <caption className="sr-only">{t("list.caption")}</caption>
            <thead className="border-b border-line bg-surface text-xs text-fg-subtle">
              <tr>
                <th scope="col" className="px-4 py-2.5 font-medium">
                  {t("list.titleCol")}
                </th>
                <th scope="col" className="px-4 py-2.5 font-medium">
                  {t("list.kind")}
                </th>
                <th scope="col" className="px-4 py-2.5 font-medium">
                  {t("list.project")}
                </th>
                <th scope="col" className="px-4 py-2.5 font-medium">
                  {t("list.updated")}
                </th>
                <th scope="col" className="px-4 py-2.5 font-medium">
                  {t("list.sync")}
                </th>
              </tr>
            </thead>
            <tbody className="divide-y divide-line">
              {documents.map((document) => (
                <tr key={document.id}>
                  <th scope="row" className="px-4 py-3 font-medium">
                    <Link href={documentHref(document.id)} className="text-fg hover:text-accent hover:underline">
                      {document.title}
                    </Link>
                    {document.source !== "manual" ? (
                      <span className="ml-2 text-xs font-normal text-fg-subtle">{t(`sources.${document.source}`)}</span>
                    ) : null}
                  </th>
                  <td className="px-4 py-3">
                    <Badge tone="neutral">{t(`kinds.${document.kind}`)}</Badge>
                  </td>
                  <td className="px-4 py-3 font-mono text-xs text-fg-muted">{document.project?.key ?? "–"}</td>
                  <td className="px-4 py-3 text-xs text-fg-muted">
                    <time
                      dateTime={document.updated_at}
                      title={format.dateTime(new Date(document.updated_at), { dateStyle: "medium", timeStyle: "short" })}
                    >
                      {t("list.updatedBy", {
                        when: format.relativeTime(new Date(document.updated_at), now),
                        name: document.updated_by?.name ?? t("editor.someone"),
                      })}
                    </time>
                  </td>
                  <td className="px-4 py-3 text-xs">
                    <SyncStatus sync={document.sync} now={now} showLink={false} />
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </>
  );
}
