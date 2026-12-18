import Link from "next/link";
import { getTranslations } from "next-intl/server";

export default async function NotFound() {
  const t = await getTranslations("notFound");

  return (
    <main className="grid min-h-dvh place-items-center px-4">
      <div className="max-w-sm text-center">
        <p className="font-mono text-sm text-fg-subtle">404</p>
        <h1 className="mt-2 text-2xl font-semibold tracking-tight text-fg">{t("title")}</h1>
        <p className="mt-2 text-sm text-fg-muted">{t("body")}</p>
        <Link href="/" className="mt-6 inline-block text-sm font-medium text-accent underline-offset-4 hover:underline">
          {t("back")}
        </Link>
      </div>
    </main>
  );
}
