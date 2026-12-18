import { describe, expect, it } from "vitest";

import type { GeneratedItem } from "@/lib/api/test-data";

import { batchClipboardText, exportFileName, flattenRecord, isValidTableName, parseBatchLines, recordTitle } from "./values";

const address = {
  street: "Rua das Flores",
  number: "12",
  complement: null,
  neighborhood: "Centro",
  city: "Campinas",
  uf: "SP",
  cep: "13010-100",
} as const;

const person: GeneratedItem = {
  name: "Ana Souza Lima",
  sex: "female",
  birth_date: "1990-05-17",
  age: 36,
  cpf: "529.982.247-25",
  rg: "03.021.415-4",
  email: "ana.lima@example.com",
  mobile_phone: "(19) 98765-4321",
  address,
};

describe("exportFileName", () => {
  it("names the file after the kind, count and seed", () => {
    expect(exportFileName("cpf", 5, 42, "csv")).toBe("test-data-cpf-5-seed-42.csv");
  });

  it("uses dashes in multi-word kinds and the format as extension", () => {
    expect(exportFileName("titulo_eleitor", 10_000, 9_007_199_254_740_991, "sql")).toBe(
      "test-data-titulo-eleitor-10000-seed-9007199254740991.sql",
    );
    expect(exportFileName("bank_account", 1, 0, "json")).toBe("test-data-bank-account-1-seed-0.json");
  });
});

describe("isValidTableName", () => {
  it.each(["people", "qa.people", "_tmp1", " customers "])("accepts %j", (name) => {
    expect(isValidTableName(name)).toBe(true);
  });

  it.each(["", "1people", "people; drop table users", "a.b.c", '"people"', "peo-ple"])("refuses %j", (name) => {
    expect(isValidTableName(name)).toBe(false);
  });
});

describe("parseBatchLines", () => {
  it("keeps non-blank lines, trimmed, with their line numbers", () => {
    expect(parseBatchLines("529.982.247-25\r\n\n  111.111.111-11  \n")).toEqual([
      { line: 1, value: "529.982.247-25" },
      { line: 3, value: "111.111.111-11" },
    ]);
  });
});

describe("flattenRecord", () => {
  it("flattens the address into address_* fields, in order", () => {
    const fields = flattenRecord(person);
    expect(fields.map(([key]) => key)).toEqual([
      "name",
      "sex",
      "birth_date",
      "age",
      "cpf",
      "rg",
      "email",
      "mobile_phone",
      "address_street",
      "address_number",
      "address_complement",
      "address_neighborhood",
      "address_city",
      "address_uf",
      "address_cep",
    ]);
    expect(Object.fromEntries(fields)).toMatchObject({ age: 36, address_complement: null, address_uf: "SP" });
  });
});

describe("recordTitle", () => {
  it("picks the field that names the record", () => {
    expect(recordTitle(person)).toBe("Ana Souza Lima");
    expect(recordTitle(address)).toBe("Rua das Flores, 12");
    expect(recordTitle("529.982.247-25")).toBe("529.982.247-25");
  });
});

describe("batchClipboardText", () => {
  it("puts documents one per line and records as JSON", () => {
    expect(batchClipboardText(["a", "b"])).toBe("a\nb");
    expect(JSON.parse(batchClipboardText([person]))).toEqual([person]);
  });
});
