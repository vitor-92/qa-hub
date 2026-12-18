import Link from "next/link";
import { FolderKanban } from "lucide-react";
import { getTranslations } from "next-intl/server";

import { EmptyState } from "@/components/ui/empty-state";

/** Shown on the Tests pages while the workspace has no active project. */
export async function NoProject({ canManageProjects }: { canManageProjects: boolean }) {
  const t = await getTranslations("testCases.noProject");
  return (
    <div className="flex flex-col items-start gap-5 rounded-xl border border-dashed border-line-strong p-6 sm:p-8">
      <EmptyState icon={FolderKanban} title={t("title")} body={t(canManageProjects ? "body" : "bodyReadOnly")} />
      {canManageProjects ? (
        <Link
          href="/settings/projects"
          className="inline-flex items-center rounded-lg bg-accent px-4 py-2.5 text-sm font-semibold text-on-accent hover:bg-accent-hover"
        >
          {t("action")}
        </Link>
      ) : null}
    </div>
  );
}
