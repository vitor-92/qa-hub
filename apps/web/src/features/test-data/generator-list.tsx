"use client";

import { useId, useMemo, useState, type KeyboardEvent } from "react";
import { Search } from "lucide-react";
import { useTranslations } from "next-intl";

import type { DataKind, KindCategory, KindInfo } from "@/lib/api/test-data";
import { cn } from "@/lib/cn";

import { useLabels } from "./use-labels";

interface GeneratorListProps {
  kinds: readonly KindInfo[];
  selected: DataKind;
  onSelect: (kind: DataKind) => void;
}

/** Lowercase without accents, so "titulo" finds "Título". */
function fold(text: string): string {
  return text.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
}

/** The generators grouped by category, filtered by a search box. */
export function GeneratorList({ kinds, selected, onSelect }: GeneratorListProps) {
  const t = useTranslations("testData");
  const labels = useLabels();
  const [query, setQuery] = useState("");
  const searchId = useId();

  const groups = useMemo(() => {
    const needle = fold(query.trim());
    const matches = kinds.filter(
      (info) =>
        needle === "" ||
        fold(`${labels.kind(info.kind)} ${labels.kindHint(info.kind)} ${info.kind}`).includes(needle),
    );
    const byCategory = new Map<KindCategory, KindInfo[]>();
    for (const info of matches) {
      byCategory.set(info.category, [...(byCategory.get(info.category) ?? []), info]);
    }
    return [...byCategory.entries()];
  }, [kinds, labels, query]);

  // Enter in the search box picks the first match.
  function onSearchKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    const first = groups[0]?.[1][0];
    if (event.key === "Enter" && first) {
      event.preventDefault();
      onSelect(first.kind);
    }
  }

  return (
    <nav aria-label={t("list.label")} className="flex flex-col gap-4 lg:sticky lg:top-6 lg:self-start">
      <div className="relative">
        <label htmlFor={searchId} className="sr-only">
          {t("list.search")}
        </label>
        <Search aria-hidden className="pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2 text-fg-subtle" />
        <input
          id={searchId}
          type="search"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          onKeyDown={onSearchKeyDown}
          placeholder={t("list.searchPlaceholder")}
          autoComplete="off"
          className="w-full rounded-lg border border-line-strong bg-canvas py-2 pl-9 pr-3 text-sm text-fg transition-colors placeholder:text-fg-subtle hover:border-fg-subtle"
        />
      </div>

      {groups.length === 0 ? (
        <p className="px-1 text-sm text-fg-muted">{t("list.noMatch", { query: query.trim() })}</p>
      ) : (
        groups.map(([category, items]) => (
          <section key={category} aria-labelledby={`${searchId}-${category}`}>
            <h2
              id={`${searchId}-${category}`}
              className="mb-1 px-2 text-xs font-semibold uppercase tracking-wider text-fg-subtle"
            >
              {t(`categories.${category}`)}
            </h2>
            <ul className="flex flex-col gap-0.5">
              {items.map((info) => {
                const active = info.kind === selected;
                return (
                  <li key={info.kind}>
                    <button
                      type="button"
                      onClick={() => onSelect(info.kind)}
                      aria-current={active ? "true" : undefined}
                      className={cn(
                        "w-full rounded-lg px-2 py-1.5 text-left text-sm transition-colors",
                        active
                          ? "bg-accent-soft font-semibold text-fg"
                          : "text-fg-muted hover:bg-surface-raised hover:text-fg",
                      )}
                    >
                      {labels.kind(info.kind)}
                    </button>
                  </li>
                );
              })}
            </ul>
          </section>
        ))
      )}
    </nav>
  );
}
