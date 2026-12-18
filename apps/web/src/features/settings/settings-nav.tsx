"use client";

import type { Route } from "next";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { useTranslations } from "next-intl";

import { cn } from "@/lib/cn";

const sections = [
  { id: "general", href: "/settings" },
  { id: "members", href: "/settings/members" },
  { id: "projects", href: "/settings/projects" },
] as const satisfies readonly { id: string; href: Route }[];

/** Links between the settings sections, marking the current one. */
export function SettingsNav() {
  const t = useTranslations("settings.nav");
  const pathname = usePathname();

  return (
    <nav aria-label={t("ariaLabel")} className="mb-8 border-b border-line">
      <ul className="-mb-px flex gap-1 overflow-x-auto">
        {sections.map((section) => {
          const active = pathname === section.href;
          return (
            <li key={section.id}>
              <Link
                href={section.href}
                aria-current={active ? "page" : undefined}
                className={cn(
                  "block border-b-2 px-3 py-2.5 text-sm font-medium transition-colors",
                  active
                    ? "border-accent text-fg"
                    : "border-transparent text-fg-muted hover:border-line-strong hover:text-fg",
                )}
              >
                {t(section.id)}
              </Link>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
