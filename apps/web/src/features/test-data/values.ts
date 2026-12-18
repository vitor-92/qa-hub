import type { DataKind, ExportFormat, GeneratedItem } from "@/lib/api/test-data";

/**
 * Name of an exported file: `test-data-cpf-10-seed-42.csv`. The API names
 * its attachment the same way, so a file can be traced back to its seed.
 */
export function exportFileName(kind: DataKind, count: number, seed: number, format: ExportFormat): string {
  return `test-data-${kind.replaceAll("_", "-")}-${count}-seed-${seed}.${format}`;
}

/** A table name the SQL export accepts: an identifier, optionally `schema.table`. */
export function isValidTableName(name: string): boolean {
  return /^[A-Za-z_][A-Za-z0-9_]{0,62}(\.[A-Za-z_][A-Za-z0-9_]{0,62})?$/.test(name.trim());
}

/** One line of the batch validator's input. */
export interface BatchLine {
  /** 1-based line number in the text the user pasted. */
  line: number;
  value: string;
}

/** The non-blank lines of pasted text, trimmed, with their line numbers. */
export function parseBatchLines(text: string): BatchLine[] {
  return text
    .split(/\r?\n/)
    .map((value, index) => ({ line: index + 1, value: value.trim() }))
    .filter((entry) => entry.value !== "");
}

export type FieldValue = string | number | boolean | null;

/**
 * A record as ordered `[field, value]` pairs, with a nested address
 * flattened into `address_*` fields: the same columns as the CSV export.
 */
export function flattenRecord(item: GeneratedItem): [string, FieldValue][] {
  if (typeof item === "string") {
    return [["value", item]];
  }

  const fields: [string, FieldValue][] = [];
  for (const [key, value] of Object.entries(item)) {
    if (key === "address" && typeof value === "object" && value !== null) {
      for (const [addressKey, addressValue] of Object.entries(value)) {
        fields.push([`address_${addressKey}`, (addressValue ?? null) as FieldValue]);
      }
    } else {
      fields.push([key, (value ?? null) as FieldValue]);
    }
  }
  return fields;
}

/** The field that names a record in a card heading. */
export function recordTitle(item: GeneratedItem): string {
  if (typeof item === "string") {
    return item;
  }
  if ("corporate_name" in item) {
    return item.corporate_name;
  }
  if ("name" in item) {
    return item.name;
  }
  if ("holder" in item) {
    return item.number;
  }
  if ("formatted" in item) {
    return item.formatted;
  }
  return `${item.street}, ${item.number}`;
}

/** Text to put on the clipboard for a whole batch: one value per line, or a JSON array of records. */
export function batchClipboardText(items: readonly GeneratedItem[]): string {
  if (items.every((item) => typeof item === "string")) {
    return items.join("\n");
  }
  return JSON.stringify(items, null, 2);
}
