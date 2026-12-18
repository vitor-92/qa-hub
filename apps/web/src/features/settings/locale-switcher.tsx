"use client";

import { useState, useTransition, type ChangeEvent } from "react";
import { useRouter } from "next/navigation";
import { useLocale, useTranslations } from "next-intl";

import { setLocale } from "@/i18n/actions";
import { locales } from "@/i18n/config";

/** Changes the interface language. The choice is stored in a cookie by a server action. */
export function LocaleSwitcher() {
  const t = useTranslations("settings.language");
  const router = useRouter();
  const currentLocale = useLocale();
  const [selected, setSelected] = useState<string>(currentLocale);
  const [pending, startTransition] = useTransition();

  function handleChange(event: ChangeEvent<HTMLSelectElement>) {
    const next = event.target.value;
    setSelected(next);
    startTransition(async () => {
      await setLocale(next);
      router.refresh();
    });
  }

  return (
    <select
      aria-label={t("label")}
      value={selected}
      onChange={handleChange}
      disabled={pending}
      className="rounded-lg border border-line-strong bg-canvas px-3 py-2 text-sm text-fg transition-colors hover:border-fg-subtle disabled:opacity-60"
    >
      {locales.map((locale) => (
        <option key={locale} value={locale} lang={locale}>
          {t(`options.${locale}`)}
        </option>
      ))}
    </select>
  );
}
