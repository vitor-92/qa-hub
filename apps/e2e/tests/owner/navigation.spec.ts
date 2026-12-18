import { expect, test } from "../../support/fixtures";

/** Rail link name, the page it opens and that page's heading. */
const MODULES = [
  { link: "AI Studio", path: "/ai-studio", heading: "AI Studio" },
  { link: "Repo Quality", path: "/repo-quality", heading: "Repo Quality" },
  { link: "Test Cases", path: "/tests/cases", heading: "Test Cases" },
  { link: "Test Cycles", path: "/tests/cycles", heading: "Test Cycles" },
  { link: "Reports", path: "/tests/reports", heading: "Reports" },
  { link: "Test Data", path: "/test-data", heading: "Test Data" },
  { link: "Docs", path: "/docs", heading: "Docs" },
  { link: "Integrations", path: "/integrations", heading: "Integrations" },
  { link: "Settings", path: "/settings", heading: "Settings" },
  { link: "Dashboard", path: "/", heading: "Dashboard" },
] as const;

test.describe("Navigation", () => {
  test("the rail opens every module and marks it as the current page", { tag: "@smoke" }, async ({ page, shell }) => {
    await page.goto("/");

    for (const module of MODULES) {
      await test.step(module.link, async () => {
        await shell.navLink(module.link).click();

        await expect(page).toHaveURL(module.path);
        await expect(shell.pageHeading).toHaveText(module.heading);
        await expect(shell.navLink(module.link)).toHaveAttribute("aria-current", "page");
      });
    }
  });

  test("the settings tabs move between general, members and projects", async ({ page }) => {
    await page.goto("/settings");
    const tabs = page.getByRole("navigation", { name: "Settings sections" });

    await tabs.getByRole("link", { name: "Members" }).click();
    await expect(page).toHaveURL("/settings/members");
    await expect(page.getByRole("heading", { level: 2, name: "Members" })).toBeVisible();

    await tabs.getByRole("link", { name: "Projects" }).click();
    await expect(page).toHaveURL("/settings/projects");
    await expect(tabs.getByRole("link", { name: "Projects" })).toHaveAttribute("aria-current", "page");
  });
});
