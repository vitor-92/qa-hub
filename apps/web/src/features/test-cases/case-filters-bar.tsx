"use client";

import { useState, type FormEvent, type ReactNode } from "react";
import { Search, X } from "lucide-react";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { CheckboxMenu } from "@/components/ui/checkbox-menu";
import { SelectField } from "@/components/ui/select-field";

import { clearFilters, hasActiveFilters, withFilters, type CaseFilters } from "./filters";
import { AUTOMATIONS, CASE_TYPES, PRIORITIES, STATUSES } from "./options";

interface CaseFiltersBarProps {
  filters: CaseFilters;
  /** Buttons placed at the end of the search row. */
  actions?: ReactNode;
  members: readonly { id: string; name: string }[];
  onChange: (filters: CaseFilters) => void;
}

/** Search and facet filters of the case list. Every change lands in the URL. */
export function CaseFiltersBar({ filters, actions, members, onChange }: CaseFiltersBarProps) {
  const t = useTranslations("testCases.filters");
  const tEnums = useTranslations("testCases.enums");
  const [query, setQuery] = useState(filters.q);
  // Follow the URL when it changes elsewhere (back button, clearing filters).
  const [syncedQuery, setSyncedQuery] = useState(filters.q);
  if (syncedQuery !== filters.q) {
    setSyncedQuery(filters.q);
    setQuery(filters.q);
  }

  function handleSearch(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    onChange(withFilters(filters, { q: query.trim() }));
  }

  const facetProps = { anyLabel: t("any"), clearLabel: t("clearFacet") };

  return (
    <div role="search" aria-label={t("label")} className="flex flex-col gap-3">
      <div className="flex flex-wrap gap-2">
        <form onSubmit={handleSearch} className="flex min-w-64 flex-1 gap-2">
          <label className="relative flex min-w-0 flex-1 items-center">
            <span className="sr-only">{t("search")}</span>
            <Search aria-hidden className="pointer-events-none absolute left-3 size-4 text-fg-subtle" />
            <input
              type="search"
              name="q"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder={t("searchPlaceholder")}
              maxLength={200}
              className="w-full rounded-lg border border-line-strong bg-canvas py-2 pl-9 pr-3 text-sm text-fg placeholder:text-fg-subtle hover:border-fg-subtle"
            />
          </label>
          <Button type="submit" variant="secondary">
            {t("searchAction")}
          </Button>
        </form>
        {actions}
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <CheckboxMenu
          label={t("status")}
          options={STATUSES.map((value) => ({ value, label: tEnums(`status.${value}`) }))}
          selected={filters.statuses}
          onChange={(statuses) => onChange(withFilters(filters, { statuses }))}
          {...facetProps}
        />
        <CheckboxMenu
          label={t("priority")}
          options={PRIORITIES.map((value) => ({ value, label: tEnums(`priority.${value}`) }))}
          selected={filters.priorities}
          onChange={(priorities) => onChange(withFilters(filters, { priorities }))}
          {...facetProps}
        />
        <CheckboxMenu
          label={t("type")}
          options={CASE_TYPES.map((value) => ({ value, label: tEnums(`type.${value}`) }))}
          selected={filters.types}
          onChange={(types) => onChange(withFilters(filters, { types }))}
          {...facetProps}
        />
        <CheckboxMenu
          label={t("automation")}
          options={AUTOMATIONS.map((value) => ({ value, label: tEnums(`automation.${value}`) }))}
          selected={filters.automations}
          onChange={(automations) => onChange(withFilters(filters, { automations }))}
          {...facetProps}
        />
        <div className="w-52">
          <SelectField
            label={t("owner")}
            labelHidden
            value={filters.ownerId ?? ""}
            onChange={(event) => onChange(withFilters(filters, { ownerId: event.target.value || null }))}
            compact
            options={[
              { value: "", label: t("anyOwner") },
              ...members.map((member) => ({ value: member.id, label: member.name })),
            ]}
          />
        </div>
        {filters.label ? (
          <button
            type="button"
            onClick={() => onChange(withFilters(filters, { label: null }))}
            className="flex items-center gap-1.5 rounded-lg border border-accent/60 bg-accent-soft px-3 py-2 text-sm text-fg"
          >
            <span className="text-fg-subtle">{t("labelFilter")}:</span>
            {filters.label}
            <X aria-hidden className="size-3.5" />
            <span className="sr-only">{t("removeLabel")}</span>
          </button>
        ) : null}
        <label className="flex items-center gap-2 px-1 text-sm text-fg-muted">
          <input
            type="checkbox"
            className="size-4 accent-[var(--qa-accent)]"
            checked={filters.archived}
            onChange={(event) => onChange(withFilters(filters, { archived: event.target.checked }))}
          />
          {t("archived")}
        </label>
        {filters.folder !== null && filters.folder !== "root" ? (
          <label className="flex items-center gap-2 px-1 text-sm text-fg-muted">
            <input
              type="checkbox"
              className="size-4 accent-[var(--qa-accent)]"
              checked={filters.includeSubfolders}
              onChange={(event) => onChange(withFilters(filters, { includeSubfolders: event.target.checked }))}
            />
            {t("subfolders")}
          </label>
        ) : null}
        {hasActiveFilters(filters) ? (
          <Button variant="ghost" size="sm" onClick={() => onChange(clearFilters(filters))}>
            {t("clear")}
          </Button>
        ) : null}
      </div>
    </div>
  );
}
