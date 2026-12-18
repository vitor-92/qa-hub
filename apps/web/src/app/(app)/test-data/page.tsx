import type { Metadata } from "next";
import { getTranslations } from "next-intl/server";

import { PageHeader } from "@/components/ui/page-header";
import { TestDataWorkbench } from "@/features/test-data/test-data-workbench";
import { fetchTestDataCatalog } from "@/lib/api/test-data-server";
import type { TestDataCatalog } from "@/lib/api/test-data";
import { getSessionToken } from "@/lib/auth/session";

export async function generateMetadata(): Promise<Metadata> {
  const t = await getTranslations("testData");
  return { title: t("title"), description: t("description") };
}

async function loadCatalog(): Promise<TestDataCatalog | null> {
  const sessionToken = await getSessionToken();
  if (!sessionToken) {
    return null;
  }
  try {
    return await fetchTestDataCatalog(sessionToken);
  } catch {
    // The shell already shows that the API is down; the page says what is missing.
    return null;
  }
}

export default async function TestDataPage() {
  const t = await getTranslations("testData");
  const catalog = await loadCatalog();

  return (
    <>
      <PageHeader title={t("title")} description={t("description")} />
      {catalog ? (
        <TestDataWorkbench catalog={catalog} />
      ) : (
        <p className="text-sm text-fg-muted">{t("unavailable")}</p>
      )}
    </>
  );
}
