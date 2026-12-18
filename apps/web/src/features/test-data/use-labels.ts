"use client";

import { useMessages, useTranslations } from "next-intl";

import type { DataKind, InvalidValue, OptionName, OptionSpec } from "@/lib/api/test-data";

import type { FieldValue } from "./values";

type Choice = NonNullable<OptionSpec["choices"]>[number];

/** Labels for names the API sends as data: kinds, options, choices, columns and error codes. */
export function useLabels() {
  const t = useTranslations("testData");
  const messages = useMessages().testData;

  const choiceLabels: Record<string, Record<string, string> | undefined> = messages.choices;
  const columnLabels: Record<string, string | undefined> = messages.columns;
  const detailLabels: Record<string, string | undefined> = messages.validate.details;

  return {
    kind: (kind: DataKind) => t(`kinds.${kind}.name`),
    kindHint: (kind: DataKind) => t(`kinds.${kind}.hint`),
    option: (name: OptionName) => t(`options.${name}`),

    /** States read "SP · São Paulo"; banks and brands keep their names; the rest are translated. */
    choice(name: OptionName, choice: Choice): string {
      if (name === "uf") {
        return `${choice.value} · ${choice.label}`;
      }
      return choiceLabels[name]?.[choice.value] ?? choice.label;
    },

    column: (key: string) => columnLabels[key] ?? key,
    detail: (key: string) => detailLabels[key] ?? key,

    value(value: FieldValue | readonly string[]): string {
      if (value === null || value === "") {
        return t("results.noValue");
      }
      if (typeof value === "boolean") {
        return value ? t("validate.yes") : t("validate.no");
      }
      if (Array.isArray(value)) {
        return value.join(", ");
      }
      return String(value);
    },

    /** Why a value is invalid, in the user's language. */
    reason(error: InvalidValue): string {
      switch (error.code) {
        case "invalid_character":
          return t("validate.errors.invalid_character", {
            character: error.character ?? "",
            position: (error.position ?? 0) + 1,
          });
        case "wrong_length":
          return t("validate.errors.wrong_length", {
            expected: error.expected_length ?? "",
            found: error.found_length ?? 0,
          });
        case "unknown_code":
          return t("validate.errors.unknown_code", { code: error.unknown_code ?? "" });
        case "empty":
        case "repeated_sequence":
        case "bad_check_digit":
        case "invalid_format":
        case "unrecognized":
          return t(`validate.errors.${error.code}`);
      }
    },
  };
}

export type Labels = ReturnType<typeof useLabels>;
