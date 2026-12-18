"use client";

import { useId } from "react";
import { useTranslations } from "next-intl";

import { SelectField } from "@/components/ui/select-field";
import { TextField } from "@/components/ui/text-field";
import type { KindInfo, OptionSpec } from "@/lib/api/test-data";

import type { GeneratorForm } from "./options-form";
import { useLabels } from "./use-labels";

interface OptionFieldsProps {
  kind: KindInfo;
  form: GeneratorForm;
  /** Translated problem with a number option, if any. */
  errorFor: (name: OptionSpec["name"]) => string | undefined;
  onChange: (name: OptionSpec["name"], value: string | boolean) => void;
}

/** One control per option the kind reads, rendered from the API's metadata. */
export function OptionFields({ kind, form, errorFor, onChange }: OptionFieldsProps) {
  const t = useTranslations("testData");
  const labels = useLabels();

  if (kind.options.length === 0) {
    return <p className="text-sm text-fg-muted">{t("options.none")}</p>;
  }

  const toggles = kind.options.filter((option) => option.control === "toggle");
  const fields = kind.options.filter((option) => option.control !== "toggle");

  return (
    <div className="flex flex-col gap-4">
      {fields.length > 0 ? (
        <div className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
          {fields.map((option) => {
            const value = form.options[option.name];
            const text = typeof value === "string" ? value : "";
            if (option.control === "select") {
              return (
                <SelectField
                  key={option.name}
                  name={option.name}
                  label={labels.option(option.name)}
                  value={text}
                  onChange={(event) => onChange(option.name, event.target.value)}
                  options={[
                    { value: "", label: t("options.any") },
                    ...(option.choices ?? []).map((choice) => ({
                      value: choice.value,
                      label: labels.choice(option.name, choice),
                    })),
                  ]}
                />
              );
            }
            return (
              <TextField
                key={option.name}
                name={option.name}
                label={labels.option(option.name)}
                inputMode="numeric"
                autoComplete="off"
                value={text}
                placeholder={option.default == null ? undefined : String(option.default)}
                onChange={(event) => onChange(option.name, event.target.value)}
                error={errorFor(option.name)}
              />
            );
          })}
        </div>
      ) : null}

      {toggles.length > 0 ? (
        <div className="flex flex-wrap gap-x-6 gap-y-2">
          {toggles.map((option) => (
            <Toggle
              key={option.name}
              label={labels.option(option.name)}
              checked={form.options[option.name] === true}
              onChange={(checked) => onChange(option.name, checked)}
            />
          ))}
        </div>
      ) : null}
    </div>
  );
}

function Toggle({ label, checked, onChange }: { label: string; checked: boolean; onChange: (checked: boolean) => void }) {
  const id = useId();
  return (
    <div className="flex items-center gap-3">
      <input
        id={id}
        type="checkbox"
        checked={checked}
        onChange={(event) => onChange(event.target.checked)}
        className="size-4 rounded border-line-strong accent-[var(--qa-accent)]"
      />
      <label htmlFor={id} className="text-sm text-fg">
        {label}
      </label>
    </div>
  );
}
