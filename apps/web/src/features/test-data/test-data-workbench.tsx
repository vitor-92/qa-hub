"use client";

import { useId, useRef, useState, type KeyboardEvent } from "react";
import { useTranslations } from "next-intl";

import type { DataKind, TestDataCatalog } from "@/lib/api/test-data";
import { cn } from "@/lib/cn";

import { AnnouncerProvider } from "./announcer";
import { GeneratorList } from "./generator-list";
import { GeneratorPanel, type GeneratedBatch } from "./generator-panel";
import { initialForm, type GeneratorForm } from "./options-form";
import { ValidatePanel } from "./validate-panel";

type Tab = "generate" | "validate";
const TABS: readonly Tab[] = ["generate", "validate"];

/** The Test Data page: a generator per kind, and a validator. */
export function TestDataWorkbench({ catalog }: { catalog: TestDataCatalog }) {
  const t = useTranslations("testData");
  const [tab, setTab] = useState<Tab>("generate");
  const tabRefs = useRef<Partial<Record<Tab, HTMLButtonElement | null>>>({});
  const baseId = useId();

  // Arrow keys move between tabs, as in the WAI-ARIA tabs pattern.
  function onTabKeyDown(event: KeyboardEvent<HTMLButtonElement>) {
    const step = event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0;
    if (step === 0) {
      return;
    }
    event.preventDefault();
    const next = TABS[(TABS.indexOf(tab) + step + TABS.length) % TABS.length] ?? tab;
    setTab(next);
    tabRefs.current[next]?.focus();
  }

  return (
    <AnnouncerProvider>
      <div role="tablist" aria-label={t("tabs.label")} className="mb-6 flex gap-1 border-b border-line">
        {TABS.map((id) => (
          <button
            key={id}
            ref={(element) => {
              tabRefs.current[id] = element;
            }}
            id={`${baseId}-${id}-tab`}
            type="button"
            role="tab"
            aria-selected={tab === id}
            aria-controls={`${baseId}-${id}-panel`}
            tabIndex={tab === id ? 0 : -1}
            onClick={() => setTab(id)}
            onKeyDown={onTabKeyDown}
            className={cn(
              "-mb-px border-b-2 px-4 py-2 text-sm font-semibold transition-colors",
              tab === id ? "border-accent text-fg" : "border-transparent text-fg-muted hover:text-fg",
            )}
          >
            {t(`tabs.${id}`)}
          </button>
        ))}
      </div>

      {/* Both panels stay mounted, so switching tabs keeps forms and results. */}
      <div
        role="tabpanel"
        id={`${baseId}-generate-panel`}
        aria-labelledby={`${baseId}-generate-tab`}
        hidden={tab !== "generate"}
      >
        <GenerateTab catalog={catalog} />
      </div>
      <div
        role="tabpanel"
        id={`${baseId}-validate-panel`}
        aria-labelledby={`${baseId}-validate-tab`}
        hidden={tab !== "validate"}
      >
        <ValidatePanel kinds={catalog.kinds} maxBatch={catalog.max_validate_batch} />
      </div>
    </AnnouncerProvider>
  );
}

function GenerateTab({ catalog }: { catalog: TestDataCatalog }) {
  const [selected, setSelected] = useState<DataKind>(catalog.kinds[0]?.kind ?? "cpf");
  // One form and one batch per generator, so switching back keeps both.
  const [forms, setForms] = useState<Partial<Record<DataKind, GeneratorForm>>>({});
  const [batches, setBatches] = useState<Partial<Record<DataKind, GeneratedBatch>>>({});

  const kind = catalog.kinds.find((info) => info.kind === selected);
  if (!kind) {
    return null;
  }

  return (
    <div className="grid gap-6 lg:grid-cols-[14rem_minmax(0,1fr)]">
      <GeneratorList kinds={catalog.kinds} selected={selected} onSelect={setSelected} />
      <GeneratorPanel
        // A fresh panel per generator resets its validation messages.
        key={kind.kind}
        kind={kind}
        maxBatch={catalog.max_batch}
        form={forms[kind.kind] ?? initialForm(kind)}
        onFormChange={(form) => setForms((current) => ({ ...current, [kind.kind]: form }))}
        batch={batches[kind.kind]}
        onGenerated={(batch) => setBatches((current) => ({ ...current, [kind.kind]: batch }))}
      />
    </div>
  );
}
