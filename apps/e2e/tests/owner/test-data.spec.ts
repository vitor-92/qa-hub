import { readFile } from "node:fs/promises";

import { BASE_URL } from "../../support/env";
import { expect, test } from "../../support/fixtures";
import { TestDataPage } from "../../support/pages/test-data-page";

const MASKED_CPF = /^\d{3}\.\d{3}\.\d{3}-\d{2}$/;

test.describe("Test data", () => {
  let testData: TestDataPage;

  test.beforeEach(async ({ page }) => {
    testData = new TestDataPage(page);
    await testData.goto();
  });

  test("the same seed generates the same CPFs", { tag: ["@smoke", "@test-data"] }, async () => {
    await testData.generate({ count: 5, seed: 2026 });
    await expect(testData.resultItems).toHaveCount(5);
    const first = await testData.values();

    // Something else in between, so the second batch is a fresh response.
    await testData.generate({ count: 2, seed: 1 });
    await expect(testData.resultItems).toHaveCount(2);

    await testData.generate({ count: 5, seed: 2026 });
    await expect(testData.resultItems).toHaveCount(5);
    const second = await testData.values();

    expect(second).toEqual(first);
    for (const cpf of first) {
      expect(cpf).toMatch(MASKED_CPF);
    }
    await expect(testData.results.getByText("2026", { exact: true })).toBeVisible();
  });

  test("copying a value confirms it on screen and to assistive tech", { tag: "@test-data" }, async ({
    page,
    context,
  }) => {
    await context.grantPermissions(["clipboard-read", "clipboard-write"], { origin: BASE_URL });
    await testData.generate({ count: 3, seed: 7 });
    await expect(testData.resultItems).toHaveCount(3);
    const [cpf] = await testData.values();

    const copy = testData.results.getByRole("button", { name: `Copy ${cpf}` });
    await copy.click();

    await expect(testData.status).toHaveText(`Copied ${cpf}.`);
    await expect(copy).toHaveText("Copied");
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(cpf);
  });

  test("a person is generated with all of its fields", { tag: "@test-data" }, async ({ page }) => {
    await testData.pick("Person");
    await expect(page.getByRole("heading", { level: 2, name: "Person", exact: true })).toBeVisible();

    await testData.generate({ count: 3, seed: 42 });

    await expect(testData.records).toHaveCount(3);
    const person = testData.records.first();
    for (const field of ["Name", "Birth date", "Age", "CPF", "RG", "Email", "Mobile phone", "Street", "City", "CEP"]) {
      await expect(person.getByRole("term").filter({ hasText: new RegExp(`^${field}$`) })).toBeVisible();
    }
    await expect(person.getByRole("definition").filter({ hasText: MASKED_CPF })).toBeVisible();
  });

  test("the batch downloads as a CSV file named after its seed", { tag: "@test-data" }, async ({ page }) => {
    await testData.generate({ count: 5, seed: 7 });
    await expect(testData.resultItems).toHaveCount(5);
    const shown = await testData.values();

    const downloading = page.waitForEvent("download");
    await page.getByRole("button", { name: "Download CSV" }).click();
    const download = await downloading;

    expect(download.suggestedFilename()).toBe("test-data-cpf-5-seed-7.csv");
    const lines = (await readFile(await download.path(), "utf8")).split("\r\n").filter(Boolean);
    expect(lines[0]).toBe("cpf");
    expect(lines.slice(1)).toEqual(shown);
    await expect(testData.status).toHaveText("Downloaded test-data-cpf-5-seed-7.csv.");
  });

  test("the validator accepts a valid CPF and explains an invalid one", { tag: ["@smoke", "@test-data"] }, async ({
    page,
  }) => {
    await testData.validateTab.click();

    await testData.validate("529.982.247-25");
    await expect(page.getByRole("heading", { name: "Valid CPF" })).toBeVisible();
    await expect(page.getByText("52998224725", { exact: true })).toBeVisible();

    await testData.validate("529.982.247-24");
    await expect(page.getByRole("heading", { name: "Invalid CPF" })).toBeVisible();
    await expect(page.getByText("The check digit doesn't match.")).toBeVisible();
  });

  test("many values are validated line by line", { tag: "@test-data" }, async ({ page }) => {
    await testData.validateTab.click();
    await page.getByRole("radio", { name: "Many values" }).check();

    await page.getByLabel("Values, one per line").fill("529.982.247-25\n\n111.111.111-11\n01310-100");
    await testData.validateButton.click();

    await expect(page.getByText("2 valid, 1 invalid")).toBeVisible();
    const table = page.getByRole("table", { name: "Validation results" });
    const repeated = table.getByRole("row").filter({ has: page.getByRole("rowheader", { name: "111.111.111-11" }) });
    await expect(repeated).toContainText("3");
    await expect(repeated).toContainText("Invalid");
    await expect(repeated).toContainText("All digits are the same");
    const cep = table.getByRole("row").filter({ has: page.getByRole("rowheader", { name: "01310-100" }) });
    await expect(cep).toContainText("CEP");
  });

  test("the page speaks Brazilian Portuguese", { tag: "@test-data" }, async ({ page, context }) => {
    await context.addCookies([{ name: "qa_locale", value: "pt-BR", url: BASE_URL }]);
    await page.reload();

    await expect(page.getByRole("heading", { level: 1 })).toHaveText("Massa de dados");
    const generators = page.getByRole("navigation", { name: "Geradores" });
    await expect(generators.getByRole("heading", { name: "Documentos pessoais" })).toBeVisible();
    await expect(generators.getByRole("button", { name: "Cartão de crédito" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Gerar", exact: true })).toBeVisible();
    await expect(page.getByLabel("Com pontuação (máscara)")).toBeChecked();

    await page.getByRole("tab", { name: "Validar" }).click();
    await page.getByLabel("Valor", { exact: true }).fill("529.982.247-24");
    await page.getByRole("button", { name: "Validar", exact: true }).click();
    await expect(page.getByRole("heading", { name: "CPF inválido" })).toBeVisible();
    await expect(page.getByText("O dígito verificador não confere.")).toBeVisible();
  });
});
