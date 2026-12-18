import type { ReactNode } from "react";
import { getTranslations } from "next-intl/server";

import { Logo } from "@/components/shell/logo";
import { LocaleSwitcher } from "@/features/settings/locale-switcher";

/** Frame of the signed-out pages: brand, the form and a language switcher. */
export default async function AuthLayout({ children }: { children: ReactNode }) {
  const t = await getTranslations("app");

  return (
    <div className="flex min-h-dvh flex-col items-center justify-center px-4 py-10">
      <div className="w-full max-w-sm">
        <div className="mb-6 flex items-center gap-3">
          <Logo label={t("name")} size="lg" />
          <div>
            <p className="text-base font-semibold text-fg">{t("name")}</p>
            <p className="text-xs text-fg-muted">{t("tagline")}</p>
          </div>
        </div>
        <main>{children}</main>
        <div className="mt-6 flex justify-end">
          <LocaleSwitcher />
        </div>
      </div>
    </div>
  );
}
