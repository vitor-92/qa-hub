import type { Project } from "@/lib/api";
import { PageHeader } from "@/components/ui/page-header";

import { ProjectPicker } from "./project-picker";

interface TestsHeaderProps {
  title: string;
  description: string;
  /** Every project of the workspace; only active ones can be picked. */
  projects: readonly Project[];
  activeProjectId: string | null;
}

/** Page header of the Tests pages, with the project picker on the right. */
export function TestsHeader({ title, description, projects, activeProjectId }: TestsHeaderProps) {
  const choices = projects.filter((project) => project.archived_at == null);
  return (
    <PageHeader
      title={title}
      description={description}
      actions={
        activeProjectId && choices.length > 0 ? (
          <ProjectPicker
            projects={choices.map(({ id, key, name }) => ({ id, key, name }))}
            activeProjectId={activeProjectId}
          />
        ) : undefined
      }
    />
  );
}
