import type { Messages } from "next-intl";

/** Validation results are message keys, so this module stays free of UI text. */
export type ProjectValidationKey = keyof Messages["settings"]["projects"]["validation"];

export type ProjectField = "key" | "name" | "description";
export type ProjectFieldErrors = Partial<Record<ProjectField, ProjectValidationKey>>;

/** Same rule as the API's `ProjectKey` and the database check constraint. */
export const PROJECT_KEY_PATTERN = /^[A-Z][A-Z0-9]{1,9}$/;
export const PROJECT_KEY_MIN_LENGTH = 2;
export const PROJECT_KEY_MAX_LENGTH = 10;
export const PROJECT_NAME_MIN_LENGTH = 2;
export const PROJECT_NAME_MAX_LENGTH = 80;
export const PROJECT_DESCRIPTION_MAX_LENGTH = 2000;

/** The API accepts lowercase and surrounding spaces and stores the key in uppercase. */
export function normalizeProjectKey(input: string): string {
  return input.trim().toUpperCase();
}

/** The most specific problem with a key, so the message says what to fix. */
export function validateProjectKey(input: string): ProjectValidationKey | undefined {
  const key = normalizeProjectKey(input);

  if (key === "") {
    return "keyRequired";
  }
  if (key.length < PROJECT_KEY_MIN_LENGTH || key.length > PROJECT_KEY_MAX_LENGTH) {
    return "keyLength";
  }
  if (!/^[A-Z]/.test(key)) {
    return "keyStart";
  }
  if (!PROJECT_KEY_PATTERN.test(key)) {
    return "keyCharacters";
  }
  return undefined;
}

export function validateProjectName(input: string): ProjectValidationKey | undefined {
  const length = input.trim().length;
  return length < PROJECT_NAME_MIN_LENGTH || length > PROJECT_NAME_MAX_LENGTH ? "nameLength" : undefined;
}

export function validateProjectDescription(input: string): ProjectValidationKey | undefined {
  return input.trim().length > PROJECT_DESCRIPTION_MAX_LENGTH ? "descriptionTooLong" : undefined;
}

/** Every problem in the create form at once; an empty object means valid. */
export function validateNewProject(values: Record<ProjectField, string>): ProjectFieldErrors {
  const errors: ProjectFieldErrors = {
    key: validateProjectKey(values.key),
    name: validateProjectName(values.name),
    description: validateProjectDescription(values.description),
  };
  return Object.fromEntries(Object.entries(errors).filter(([, error]) => error !== undefined));
}
