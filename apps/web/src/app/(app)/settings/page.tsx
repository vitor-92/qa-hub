import type { Metadata } from "next";
import { getTranslations } from "next-intl/server";

import { Card } from "@/components/ui/card";
import { PageHeader } from "@/components/ui/page-header";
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
  const me = await requireMe();
  const membership = me ? getActiveMembership(me) : null;

  return (
    <>
      <PageHeader title={t("title")} description={t("description")} />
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
                { label: t("workspace.role"), value: membership.role },
              ]}
            />
          ) : (
            <Unavailable message={t("workspace.none")} />
          )}
        </Card>
      </div>
    </>
  );
}
