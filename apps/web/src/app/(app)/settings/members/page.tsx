import type { Metadata } from "next";
import { getFormatter, getTranslations } from "next-intl/server";

import { MembersSection } from "@/features/members/members-section";
import { WorkspaceUnavailable } from "@/features/settings/workspace-unavailable";
import { fetchMembers } from "@/lib/api/server";
import { loadActiveWorkspace } from "@/lib/workspace/server";

export async function generateMetadata(): Promise<Metadata> {
  const t = await getTranslations("settings.members");
  return { title: t("title") };
}

export default async function MembersPage() {
  const t = await getTranslations("settings.members");
  const format = await getFormatter();
  const workspace = await loadActiveWorkspace();

  if (workspace.status !== "ready") {
    return <WorkspaceUnavailable status={workspace.status} />;
  }

  const { detail, me, sessionToken } = workspace;
  const members = await fetchMembers(sessionToken, detail.workspace.id);

  return (
    <section aria-labelledby="members-heading">
      <h2 id="members-heading" className="text-lg font-semibold text-fg">
        {t("title")}
      </h2>
      <p className="mt-1 mb-6 text-sm text-fg-muted">{t("description", { workspace: detail.workspace.name })}</p>
      <MembersSection
        workspace={{ id: detail.workspace.id, name: detail.workspace.name }}
        viewer={{ userId: me.user.id, permissions: detail.permissions, grantableRoles: detail.grantable_roles }}
        members={members.map((member) => ({
          ...member,
          joinedLabel: format.dateTime(new Date(member.joined_at), { dateStyle: "medium" }),
        }))}
      />
    </section>
  );
}
