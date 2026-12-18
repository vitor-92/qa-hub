import path from "node:path";

import { expect, test, type Page } from "@playwright/test";

import { QaHubApi } from "../support/api";
import { BASE_URL, REPO_ROOT } from "../support/env";

/**
 * Captures the README screenshots from the seeded demo data (`pnpm db:seed`).
 * Not part of the regular suite: run `pnpm --filter @qa-hub/e2e screenshots`.
 */
const OUTPUT_DIR = path.join(REPO_ROOT, "docs", "screenshots");
const DEMO = { email: "demo@qahub.dev", password: "qahub-demo-2026", workspaceSlug: "acme-qa" };

async function capture(page: Page, name: string): Promise<void> {
  // Webfonts must be in before the shot, or the text renders in a fallback face.
  await page.evaluate(async () => {
    await document.fonts.ready;
  });
  await page.screenshot({ path: path.join(OUTPUT_DIR, `${name}.png`), animations: "disabled" });
}

test("sign-in page", async ({ page }) => {
  await page.goto("/login");
  await expect(page.getByRole("heading", { name: "Sign in to QA Hub" })).toBeVisible();
  await capture(page, "login");
});

test.describe("signed in as the demo user", () => {
  test.beforeEach(async ({ page, context }) => {
    const api = new QaHubApi(page.request);
    await api.login(DEMO.email, DEMO.password);
    const demo = (await api.workspaces()).find((membership) => membership.workspace.slug === DEMO.workspaceSlug);
    if (!demo) {
      throw new Error("The demo workspace is missing. Run `pnpm db:seed` first.");
    }
    await context.addCookies([{ name: "qa_workspace", value: demo.workspace.id, url: BASE_URL, httpOnly: true }]);
  });

  test("dashboard", async ({ page }) => {
    await page.goto("/");
    await expect(page.getByText("An overview of quality in Acme QA.")).toBeVisible();
    await capture(page, "dashboard");
  });

  test("members", async ({ page }) => {
    await page.goto("/settings/members");
    await expect(page.getByRole("table", { name: "Members of Acme QA" })).toBeVisible();
    await capture(page, "members");
  });

  test("projects", async ({ page }) => {
    await page.goto("/settings/projects");
    await expect(page.getByRole("table", { name: /^Active projects/ })).toBeVisible();
    await capture(page, "projects");
  });

  test("test-data", async ({ page }) => {
    await page.goto("/test-data");
    await page.getByRole("navigation", { name: "Generators" }).getByRole("button", { name: "Person", exact: true }).click();
    await page.getByLabel("State").selectOption("SP");
    await page.getByLabel("How many").fill("4");
    await page.getByLabel("Seed", { exact: true }).fill("2026");
    await page.getByRole("button", { name: "Generate", exact: true }).click();
    await expect(page.getByRole("region", { name: /^Results/ }).getByRole("article")).toHaveCount(4);
    // Start the shot at the tabs, so the options and the first people both fit.
    await page.getByRole("tablist").evaluate((tabs) => {
      tabs.scrollIntoView({ block: "start" });
    });
    await capture(page, "test-data");
  });
});
