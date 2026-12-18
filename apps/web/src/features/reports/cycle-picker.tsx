"use client";

import type { Route } from "next";
import { useRouter } from "next/navigation";
import { useTranslations } from "next-intl";

import { SelectField } from "@/components/ui/select-field";

/** Picks which cycle the cycle report shows. */
export function CyclePicker({ cycles, selected }: { cycles: { key: string; name: string }[]; selected: string }) {
  const t = useTranslations("reports.cycle");
  const router = useRouter();
  return (
    <div className="w-full max-w-sm">
      <SelectField
        compact
        label={t("pick")}
        value={selected}
        onChange={(event) =>
          router.replace(`/tests/reports?tab=cycle&cycle=${encodeURIComponent(event.target.value)}` as Route, {
            scroll: false,
          })
        }
        options={cycles.map((cycle) => ({ value: cycle.key, label: `${cycle.key} · ${cycle.name}` }))}
      />
    </div>
  );
}
