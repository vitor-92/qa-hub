"use client";

import { useId, useState, useTransition, type FormEvent, type ReactNode } from "react";
import { useRouter } from "next/navigation";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Dialog } from "@/components/ui/dialog";
import { TextField } from "@/components/ui/text-field";
import { projectsApi, type Project } from "@/lib/api";

import { describeActionError } from "../settings/action-error";
import { ActionFeedback, type Feedback } from "../settings/action-feedback";

import { CreateProjectForm } from "./create-project-form";
import { validateProjectDescription, validateProjectName, type ProjectFieldErrors } from "./validation";

export interface ProjectRow extends Project {
  /** Creation date, already formatted for the user's locale. */
  createdLabel: string;
}

interface ProjectsSectionProps {
  workspaceId: string;
  canManage: boolean;
  projects: readonly ProjectRow[];
}

/** Active and archived projects of the workspace, with create, edit and archive. */
export function ProjectsSection({ workspaceId, canManage, projects }: ProjectsSectionProps) {
  const t = useTranslations("settings.projects");
  const router = useRouter();
  const [feedback, setFeedback] = useState<Feedback>(null);
  const [editing, setEditing] = useState<ProjectRow | null>(null);
  const [pending, startTransition] = useTransition();

  const active = projects.filter((project) => project.archived_at === null);
  const archived = projects.filter((project) => project.archived_at !== null);

  function finish(next: Feedback) {
    setFeedback(next);
    if (next?.tone === "success") {
      router.refresh();
    }
  }

  function setArchived(project: ProjectRow, archive: boolean) {
    startTransition(async () => {
      try {
        await projectsApi.update(workspaceId, project.id, { archived: archive });
        finish({
          tone: "success",
          message: t(archive ? "feedback.archived" : "feedback.restored", { key: project.key }),
        });
      } catch (error) {
        finish({ tone: "danger", error: describeActionError(error) });
      }
    });
  }

  return (
    <div className="flex flex-col gap-6">
      {canManage ? (
        <Card title={t("create.title")}>
          <CreateProjectForm workspaceId={workspaceId} onDone={finish} />
        </Card>
      ) : (
        <p className="text-sm text-fg-muted">{t("readOnly")}</p>
      )}

      <ActionFeedback feedback={feedback} />

      <ProjectTable
        title={t("activeTitle")}
        empty={t("emptyActive")}
        projects={active}
        renderActions={
          canManage
            ? (project) => (
                <>
                  <Button
                    variant="ghost"
                    size="sm"
                    onClick={() => setEditing(project)}
                    aria-label={t("editLabel", { name: project.name })}
                  >
                    {t("edit")}
                  </Button>
                  <Button
                    variant="ghost"
                    size="sm"
                    disabled={pending}
                    onClick={() => setArchived(project, true)}
                    aria-label={t("archiveLabel", { name: project.name })}
                  >
                    {t("archive")}
                  </Button>
                </>
              )
            : undefined
        }
      />

      <ProjectTable
        title={t("archivedTitle")}
        empty={t("emptyArchived")}
        projects={archived}
        muted
        renderActions={
          canManage
            ? (project) => (
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={pending}
                  onClick={() => setArchived(project, false)}
                  aria-label={t("restoreLabel", { name: project.name })}
                >
                  {t("restore")}
                </Button>
              )
            : undefined
        }
      />

      <Dialog
        open={editing !== null}
        onClose={() => setEditing(null)}
        title={t("editDialog.title", { key: editing?.key ?? "" })}
      >
        {editing ? (
          <EditProjectForm
            // Fresh form state for each project.
            key={editing.id}
            project={editing}
            workspaceId={workspaceId}
            onCancel={() => setEditing(null)}
            onDone={(next) => {
              setEditing(null);
              finish(next);
            }}
          />
        ) : null}
      </Dialog>
    </div>
  );
}

interface ProjectTableProps {
  title: string;
  empty: string;
  projects: readonly ProjectRow[];
  muted?: boolean;
  renderActions?: (project: ProjectRow) => ReactNode;
}

function ProjectTable({ title, empty, projects, muted = false, renderActions }: ProjectTableProps) {
  const t = useTranslations("settings.projects");
  const headingId = useId();

  return (
    <section aria-labelledby={headingId}>
      <h2 id={headingId} className="mb-3 text-base font-semibold text-fg">
        {title} <span className="font-mono text-sm font-normal text-fg-subtle">({projects.length})</span>
      </h2>
      {projects.length === 0 ? (
        <p className="rounded-xl border border-dashed border-line px-4 py-6 text-sm text-fg-muted">{empty}</p>
      ) : (
        <div className="overflow-x-auto rounded-xl border border-line bg-surface">
          <table aria-labelledby={headingId} className="w-full min-w-[40rem] text-left text-sm">
            <thead className="border-b border-line text-xs text-fg-subtle">
              <tr>
                <th scope="col" className="px-4 py-3 font-medium">
                  {t("columns.key")}
                </th>
                <th scope="col" className="px-4 py-3 font-medium">
                  {t("columns.name")}
                </th>
                <th scope="col" className="px-4 py-3 font-medium">
                  {t("columns.description")}
                </th>
                <th scope="col" className="px-4 py-3 font-medium">
                  {t("columns.created")}
                </th>
                {renderActions ? (
                  <th scope="col" className="px-4 py-3 font-medium">
                    <span className="sr-only">{t("columns.actions")}</span>
                  </th>
                ) : null}
              </tr>
            </thead>
            <tbody className={muted ? "text-fg-muted" : undefined}>
              {projects.map((project) => (
                <tr key={project.id} className="border-b border-line last:border-b-0">
                  <td className="px-4 py-3 font-mono font-semibold">{project.key}</td>
                  <th scope="row" className={muted ? "px-4 py-3 font-medium" : "px-4 py-3 font-medium text-fg"}>
                    {project.name}
                  </th>
                  <td className="max-w-xs truncate px-4 py-3 text-fg-muted" title={project.description}>
                    {project.description || "–"}
                  </td>
                  <td className="px-4 py-3 text-fg-muted">{project.createdLabel}</td>
                  {renderActions ? (
                    <td className="px-4 py-3">
                      <div className="flex justify-end gap-1">{renderActions(project)}</div>
                    </td>
                  ) : null}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}

interface EditProjectFormProps {
  project: ProjectRow;
  workspaceId: string;
  onCancel: () => void;
  onDone: (feedback: Feedback) => void;
}

function EditProjectForm({ project, workspaceId, onCancel, onDone }: EditProjectFormProps) {
  const t = useTranslations("settings.projects");
  const [errors, setErrors] = useState<ProjectFieldErrors>({});
  const [pending, setPending] = useState(false);

  async function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const data = new FormData(event.currentTarget);
    const name = String(data.get("name") ?? "").trim();
    const description = String(data.get("description") ?? "").trim();

    const found: ProjectFieldErrors = {};
    const nameError = validateProjectName(name);
    const descriptionError = validateProjectDescription(description);
    if (nameError) found.name = nameError;
    if (descriptionError) found.description = descriptionError;
    setErrors(found);
    if (nameError || descriptionError) {
      return;
    }

    setPending(true);
    try {
      await projectsApi.update(workspaceId, project.id, { name, description });
      onDone({ tone: "success", message: t("feedback.updated", { key: project.key }) });
    } catch (error) {
      onDone({ tone: "danger", error: describeActionError(error) });
    } finally {
      setPending(false);
    }
  }

  return (
    <form onSubmit={handleSubmit} noValidate className="flex flex-col gap-4">
      <TextField
        label={t("create.name")}
        name="name"
        defaultValue={project.name}
        autoComplete="off"
        required
        error={errors.name && t(`validation.${errors.name}`)}
      />
      <TextField
        label={t("create.description")}
        name="description"
        defaultValue={project.description}
        autoComplete="off"
        hint={t("create.descriptionHint")}
        error={errors.description && t(`validation.${errors.description}`)}
      />
      <div className="flex flex-wrap justify-end gap-3">
        <Button variant="secondary" onClick={onCancel}>
          {t("editDialog.cancel")}
        </Button>
        <Button type="submit" disabled={pending}>
          {pending ? t("editDialog.saving") : t("editDialog.save")}
        </Button>
      </div>
    </form>
  );
}
