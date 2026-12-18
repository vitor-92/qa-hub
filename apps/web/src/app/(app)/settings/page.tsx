import type { Metadata } from "next";
import { getTranslations } from "next-intl/server";

import { Card } from "@/components/ui/card";
import { DetailList } from "@/features/settings/detail-list";
import { LocaleSwitcher } from "@/features/settings/locale-switcher";
import { getActiveMembership, requireMe } from "@/lib/auth/session";

export async function generateMetadata(): Promise<Metadata> {
  const t = await getTranslations("settings");
  return { title: t("title") };
}

function Unavailable({ message }: { message: string }) {
  return <p className="text-sm text-fg-muted">{message}</p>;
}

export default async function SettingsPage() {
  const t = await getTranslations("settings");
  const tRoles = await getTranslations("roles");
  const me = await requireMe();
  const membership = me ? await getActiveMembership(me) : null;

  return (
    <div className="flex max-w-3xl flex-col gap-6">
      <Card title={t("language.title")} description={t("language.description")}>
        <LocaleSwitcher />
      </Card>

      <Card title={t("account.title")}>
        {me ? (
          <DetailList
            items={[
              { label: t("account.name"), value: me.user.name },
              { label: t("account.email"), value: me.user.email },
            ]}
          />
        ) : (
          <Unavailable message={t("unavailable")} />
        )}
      </Card>

      <Card title={t("workspace.title")}>
        {!me ? (
          <Unavailable message={t("unavailable")} />
        ) : membership ? (
          <DetailList
            items={[
              { label: t("workspace.name"), value: membership.workspace.name },
              { label: t("workspace.role"), value: tRoles(membership.role) },
              { label: t("workspace.slug"), value: membership.workspace.slug },
            ]}
          />
        ) : (
          <Unavailable message={t("workspace.none")} />
        )}
      </Card>
    </div>
  );
}
