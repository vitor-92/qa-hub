"use client";

import { useTransition } from "react";
import { useRouter } from "next/navigation";
import { useTranslations } from "next-intl";

import { SelectField } from "@/components/ui/select-field";
import { selectProject } from "@/lib/project/actions";

interface ProjectPickerProps {
  projects: readonly { id: string; key: string; name: string }[];
  activeProjectId: string;
}

/** Switches the project the Tests pages show. The choice is kept in a cookie. */
export function ProjectPicker({ projects, activeProjectId }: ProjectPickerProps) {
  const t = useTranslations("testCases.projectPicker");
  const router = useRouter();
  const [pending, startTransition] = useTransition();

  return (
    <div className="w-60">
      <SelectField
        label={t("label")}
        value={activeProjectId}
        disabled={pending}
        options={projects.map((project) => ({ value: project.id, label: `${project.key} · ${project.name}` }))}
        onChange={(event) => {
          const projectId = event.target.value;
          startTransition(async () => {
            await selectProject(projectId);
            // Folders and filters belong to the previous project.
            router.push("/tests/cases");
            router.refresh();
          });
        }}
      />
    </div>
  );
}
