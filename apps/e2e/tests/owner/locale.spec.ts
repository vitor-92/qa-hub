import { expect, test } from "../../support/fixtures";

test.describe("Language", () => {
  test("switching to Brazilian Portuguese translates the interface", async ({ page, shell }) => {
    await page.goto("/settings");

    await page.getByLabel("Interface language").selectOption({ label: "Português (Brasil)" });

    await expect(shell.pageHeading).toHaveText("Configurações");
    await expect(page.locator("html")).toHaveAttribute("lang", "pt-BR");
    const nav = page.getByRole("navigation", { name: "Navegação principal" });
    await expect(nav.getByRole("link", { name: "Painel", exact: true })).toBeVisible();
    await expect(page.getByRole("button", { name: "Sair" })).toBeVisible();

    // The choice survives a reload because it lives in a cookie.
    await page.reload();
    await expect(shell.pageHeading).toHaveText("Configurações");
  });
});
