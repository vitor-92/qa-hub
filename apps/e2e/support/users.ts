import { randomUUID } from "node:crypto";

/** Long enough for the API's 10-character minimum. */
export const PASSWORD = "e2e-passphrase-2026";

export interface TestUser {
  id: string;
  name: string;
  email: string;
  password: string;
}

/** A short id that keeps names and emails unique across runs and workers. */
export function uniqueId(): string {
  return randomUUID().slice(0, 8);
}

/** Account details nobody has used yet, so every run starts from a clean slate. */
export function newAccount(label: string): Omit<TestUser, "id"> {
  const id = uniqueId();
  return {
    name: `${label} ${id}`,
    email: `e2e-${label.toLowerCase().replace(/\s+/g, "-")}-${id}@example.com`,
    password: PASSWORD,
  };
}
