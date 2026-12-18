import type { Metadata } from "next";
import { getTranslations } from "next-intl/server";

import { Card } from "@/components/ui/card";
import { PageHeader } from "@/components/ui/page-header";
import { IntegrationsView } from "@/features/integrations/integrations-view";
import { WorkspaceUnavailable } from "@/features/settings/workspace-unavailable";
import type { IntegrationsOverview } from "@/lib/api/integrations";
import { fetchIntegrations, isIntegrationsDisabled } from "@/lib/api/integrations-server";
import { loadActiveWorkspace } from "@/lib/workspace/server";

export async function generateMetadata(): Promise<Metadata> {
  const t = await getTranslations("integrations");
  return { title: t("title"), description: t("description") };
}

export default async function IntegrationsPage() {
  const t = await getTranslations("integrations");
  const workspace = await loadActiveWorkspace();
  const header = <PageHeader title={t("title")} description={t("description")} />;

  if (workspace.status !== "ready") {
    return (
      <>
        {header}
        <WorkspaceUnavailable status={workspace.status} />
      </>
    );
  }

  const workspaceId = workspace.detail.workspace.id;
  let overview: IntegrationsOverview | null = null;
  let disabled = false;
  try {
    overview = await fetchIntegrations(workspace.sessionToken, workspaceId);
  } catch (error) {
    disabled = isIntegrationsDisabled(error);
  }

  return (
    <>
      {header}
      {overview ? (
        <IntegrationsView
          workspaceId={workspaceId}
          overview={overview}
          canManage={workspace.detail.permissions.includes("manage_integrations")}
        />
      ) : disabled ? (
        <Card title={t("disabledTitle")}>
          <p className="text-sm text-fg-muted">{t("disabledBody")}</p>
        </Card>
      ) : (
        <p className="text-sm text-fg-muted">{t("unavailable")}</p>
      )}
    </>
  );
}
