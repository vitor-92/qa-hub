import type { ReactNode } from "react";
import { getTranslations } from "next-intl/server";

import { PageHeader } from "@/components/ui/page-header";
import { SettingsNav } from "@/features/settings/settings-nav";

/** The settings header and the tabs between its sections. */
export default async function SettingsLayout({ children }: { children: ReactNode }) {
  const t = await getTranslations("settings");

  return (
    <>
      <PageHeader title={t("title")} description={t("description")} />
      <SettingsNav />
      {children}
    </>
  );
}
