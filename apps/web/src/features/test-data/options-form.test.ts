import { describe, expect, it } from "vitest";

import type { KindInfo } from "@/lib/api/test-data";

import { initialForm, toGenerateInput, validateForm, type GeneratorForm } from "./options-form";

const cpf: KindInfo = {
  kind: "cpf",
  category: "personal_documents",
  output: "text",
  is_validatable: true,
  columns: ["cpf"],
  options: [
    { name: "masked", control: "toggle" },
    {
      name: "uf",
      control: "select",
      choices: [
        { value: "SP", label: "São Paulo" },
        { value: "RJ", label: "Rio de Janeiro" },
      ],
    },
  ],
};

const person: KindInfo = {
  kind: "person",
  category: "records",
  output: "record",
  is_validatable: false,
  columns: ["name"],
  options: [
    { name: "masked", control: "toggle" },
    { name: "min_age", control: "number", min: 0, max: 120, default: 18 },
    { name: "max_age", control: "number", min: 0, max: 120, default: 80 },
  ],
};

function form(kind: KindInfo, changes: Partial<GeneratorForm> = {}): GeneratorForm {
  const start = initialForm(kind);
  return { ...start, ...changes, options: { ...start.options, ...changes.options } };
}

describe("initialForm", () => {
  it("starts masked, with selects unset and numbers at their defaults", () => {
    expect(initialForm(cpf)).toEqual({ count: "10", seed: "", options: { masked: true, uf: "" } });
    expect(initialForm(person).options).toEqual({ masked: true, min_age: "18", max_age: "80" });
  });
});

describe("toGenerateInput", () => {
  it("sends only the options that are set", () => {
    expect(toGenerateInput(cpf, form(cpf, { count: " 5 ", options: { masked: false } }))).toEqual({
      kind: "cpf",
      count: 5,
      options: {},
    });
  });

  it("sends selects as strings and numbers as numbers", () => {
    expect(toGenerateInput(cpf, form(cpf, { options: { uf: "RJ" } })).options).toEqual({ masked: true, uf: "RJ" });
    expect(toGenerateInput(person, form(person, { options: { min_age: "30" } })).options).toEqual({
      masked: true,
      min_age: 30,
      max_age: 80,
    });
  });

  it("drops options another kind left behind", () => {
    const leftover = form(cpf, { options: { uf: "SP", sex: "female" } });
    expect(toGenerateInput(cpf, leftover).options).not.toHaveProperty("sex");
  });

  it("uses the typed seed, or the one that reproduces an earlier batch", () => {
    expect(toGenerateInput(cpf, form(cpf, { seed: "42" })).seed).toBe(42);
    expect(toGenerateInput(cpf, form(cpf)).seed).toBeUndefined();

    const again = toGenerateInput(cpf, form(cpf, { seed: "1" }), { seed: 7, referenceDate: "2026-07-01" });
    expect(again.seed).toBe(7);
    expect(again.options).toMatchObject({ reference_date: "2026-07-01" });
  });
});

describe("validateForm", () => {
  it("accepts the initial form", () => {
    expect(validateForm(person, initialForm(person), 10_000)).toEqual({});
  });

  it.each(["0", "10001", "", "abc", "2.5", "-1"])("refuses a count of %j", (count) => {
    expect(validateForm(cpf, form(cpf, { count }), 10_000)).toEqual({ count: "countRange" });
  });

  it.each(["x1", "1e3", "-4", "9007199254740992"])("refuses a seed of %j", (seed) => {
    expect(validateForm(cpf, form(cpf, { seed }), 10_000)).toEqual({ seed: "seedInvalid" });
  });

  it("accepts the largest seed the API takes", () => {
    expect(validateForm(cpf, form(cpf, { seed: "9007199254740991" }), 10_000)).toEqual({});
  });

  it("checks the age range and its order", () => {
    expect(validateForm(person, form(person, { options: { max_age: "121" } }), 10_000)).toEqual({
      max_age: "ageRange",
    });
    expect(validateForm(person, form(person, { options: { min_age: "60", max_age: "30" } }), 10_000)).toEqual({
      min_age: "ageOrder",
    });
    expect(validateForm(person, form(person, { options: { min_age: "", max_age: "" } }), 10_000)).toEqual({});
  });
});
