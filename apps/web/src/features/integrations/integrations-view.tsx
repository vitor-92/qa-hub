"use client";

import { useMemo, useState } from "react";
import { GitBranch } from "lucide-react";
import { useTranslations } from "next-intl";

import { Badge } from "@/components/ui/badge";
import { Card } from "@/components/ui/card";
import { integrationsApi, type IntegrationsOverview } from "@/lib/api/integrations";

import { AtlassianCard } from "./atlassian-card";
import { ProjectSettingsCard } from "./project-settings-card";

interface IntegrationsViewProps {
  workspaceId: string;
  overview: IntegrationsOverview;
  canManage: boolean;
}

/** The Integrations page: the Atlassian connection, per-project settings, and what comes next. */
export function IntegrationsView({ workspaceId, overview: loaded, canManage }: IntegrationsViewProps) {
  const t = useTranslations("integrations");
  const api = useMemo(() => integrationsApi(workspaceId), [workspaceId]);
  const [overview, setOverview] = useState(loaded);

  return (
    <div className="flex flex-col gap-6">
      {overview.custom_base_url_allowed ? (
        <p className="self-start" title={t("testModeHint")}>
          <Badge tone="warning">{t("testMode")}</Badge>
        </p>
      ) : null}
      <AtlassianCard
        api={api}
        connection={overview.atlassian ?? null}
        canManage={canManage}
        onChange={(atlassian) => {
          setOverview((current) => ({ ...current, atlassian }));
          // Readiness depends on the connection: reload it from the API.
          void api
            .overview()
            .then(setOverview)
            .catch(() => undefined);
        }}
      />
      <ProjectSettingsCard
        api={api}
        projects={overview.projects}
        connected={Boolean(overview.atlassian)}
        canManage={canManage}
        onSaved={(saved) =>
          setOverview((current) => ({
            ...current,
            projects: current.projects.map((project) => (project.project_id === saved.project_id ? saved : project)),
          }))
        }
      />
      <Card>
        <div className="flex items-start gap-4" aria-disabled="true">
          <GitBranch aria-hidden className="mt-0.5 size-6 shrink-0 text-fg-subtle" />
          <div>
            <div className="flex flex-wrap items-center gap-2">
              <h2 className="text-base font-semibold text-fg">{t("github.title")}</h2>
              <Badge tone="muted">{t("github.comingSoon")}</Badge>
            </div>
            <p className="mt-1 text-sm text-fg-muted">{t("github.body")}</p>
          </div>
        </div>
      </Card>
    </div>
  );
}
