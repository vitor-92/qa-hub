import type { GenerateInput, GenerateOptions, KindInfo, OptionName } from "@/lib/api/test-data";

/** Largest seed the API accepts: the largest integer a JavaScript number holds exactly. */
export const MAX_SEED = Number.MAX_SAFE_INTEGER;

/** Batch size the form starts with. */
export const DEFAULT_COUNT = 10;

/**
 * What the generator form holds, as typed. Toggles are booleans; selects and
 * numbers are strings, where `""` means "not set" (a random choice, or the
 * API's default).
 */
export interface GeneratorForm {
  count: string;
  seed: string;
  options: Partial<Record<OptionName, string | boolean>>;
}

export type FormField = "count" | "seed" | "min_age" | "max_age";

/** Message keys under `testData.generate.validation`. */
export type FormErrorKey = "countRange" | "seedInvalid" | "ageRange" | "ageOrder";

export type FormErrors = Partial<Record<FormField, FormErrorKey>>;

/** The form for a kind before the user touches it. Values are masked unless turned off. */
export function initialForm(kind: KindInfo): GeneratorForm {
  const options: GeneratorForm["options"] = {};
  for (const option of kind.options) {
    switch (option.control) {
      case "toggle":
        options[option.name] = option.name === "masked";
        break;
      case "select":
        options[option.name] = "";
        break;
      case "number":
        options[option.name] = option.default == null ? "" : String(option.default);
        break;
    }
  }
  return { count: String(DEFAULT_COUNT), seed: "", options };
}

/** A whole number written with digits only, or `null`. */
function parseWholeNumber(raw: string): number | null {
  const text = raw.trim();
  if (!/^\d+$/.test(text)) {
    return null;
  }
  const value = Number(text);
  return Number.isSafeInteger(value) ? value : null;
}

/** Checks the form against the kind's limits, mirroring what the API refuses. */
export function validateForm(kind: KindInfo, form: GeneratorForm, maxBatch: number): FormErrors {
  const errors: FormErrors = {};

  const count = parseWholeNumber(form.count);
  if (count === null || count < 1 || count > maxBatch) {
    errors.count = "countRange";
  }

  if (form.seed.trim() !== "" && parseWholeNumber(form.seed) === null) {
    errors.seed = "seedInvalid";
  }

  const ages: Partial<Record<"min_age" | "max_age", number>> = {};
  for (const option of kind.options) {
    if (option.control !== "number" || (option.name !== "min_age" && option.name !== "max_age")) {
      continue;
    }
    const raw = form.options[option.name];
    if (typeof raw !== "string" || raw.trim() === "") {
      continue;
    }
    const value = parseWholeNumber(raw);
    if (value === null || value < (option.min ?? 0) || value > (option.max ?? Number.MAX_SAFE_INTEGER)) {
      errors[option.name] = "ageRange";
    } else {
      ages[option.name] = value;
    }
  }
  if (ages.min_age !== undefined && ages.max_age !== undefined && ages.min_age > ages.max_age) {
    errors.min_age = "ageOrder";
  }

  return errors;
}

/**
 * The request body for a valid form. Only the options the kind reads are
 * sent; unset selects and numbers are left out so the API picks.
 */
export function toGenerateInput(
  kind: KindInfo,
  form: GeneratorForm,
  overrides: { seed?: number; referenceDate?: string } = {},
): GenerateInput {
  const options: Record<string, string | number | boolean> = {};
  for (const option of kind.options) {
    const value = form.options[option.name];
    if (option.control === "toggle") {
      if (value === true) {
        options[option.name] = true;
      }
    } else if (typeof value === "string" && value.trim() !== "") {
      options[option.name] = option.control === "number" ? Number(value.trim()) : value;
    }
  }
  if (overrides.referenceDate) {
    options.reference_date = overrides.referenceDate;
  }

  const seed = overrides.seed ?? (form.seed.trim() === "" ? undefined : Number(form.seed.trim()));
  return {
    kind: kind.kind,
    count: Number(form.count.trim()),
    ...(seed === undefined ? {} : { seed }),
    options: options as GenerateOptions,
  };
}
