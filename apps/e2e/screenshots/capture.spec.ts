import path from "node:path";

import { expect, test, type Locator, type Page } from "@playwright/test";

import { QaHubApi } from "../support/api";
import { BASE_URL, REPO_ROOT } from "../support/env";

/**
 * Captures the README screenshots from the seeded demo data (`pnpm db:seed`).
 * Not part of the regular suite: run `pnpm --filter @qa-hub/e2e screenshots`.
 */
const OUTPUT_DIR = path.join(REPO_ROOT, "docs", "screenshots");
const DEMO = {
  email: "demo@qahub.dev",
  password: "qahub-demo-2026",
  workspaceSlug: "acme-qa",
  projectKey: "CHK",
  /** A seeded case with a revision, so its history has something to compare. */
  caseTitle: "Pix QR code expires after 30 minutes",
};

async function capture(page: Page, name: string): Promise<void> {
  // Webfonts must be in before the shot, or the text renders in a fallback face.
  await page.evaluate(async () => {
    await document.fonts.ready;
  });
  await page.screenshot({ path: path.join(OUTPUT_DIR, `${name}.png`), animations: "disabled" });
}

/** Scrolls so `target` sits `margin` pixels below the top of the viewport. */
async function scrollToTop(page: Page, target: Locator, margin = 24): Promise<void> {
  await target.evaluate((element) => {
    element.scrollIntoView({ block: "start" });
  });
  await page.evaluate((offset) => {
    window.scrollBy(0, -offset);
  }, margin);
}

test("sign-in page", async ({ page }) => {
  await page.goto("/login");
  await expect(page.getByRole("heading", { name: "Sign in to QA Hub" })).toBeVisible();
  await capture(page, "login");
});

test.describe("signed in as the demo user", () => {
  let api: QaHubApi;
  let workspaceId: string;
  let projectId: string;

  test.beforeEach(async ({ page, context }) => {
    api = new QaHubApi(page.request);
    await api.login(DEMO.email, DEMO.password);
    const demo = (await api.workspaces()).find((membership) => membership.workspace.slug === DEMO.workspaceSlug);
    if (!demo) {
      throw new Error("The demo workspace is missing. Run `pnpm db:seed` first.");
    }
    workspaceId = demo.workspace.id;
    const project = (await api.projects(workspaceId)).find((candidate) => candidate.key === DEMO.projectKey);
    if (!project) {
      throw new Error(`The demo project ${DEMO.projectKey} is missing. Run \`pnpm db:seed\` first.`);
    }
    projectId = project.id;
    await context.addCookies([
      { name: "qa_workspace", value: workspaceId, url: BASE_URL, httpOnly: true },
      { name: "qa_project", value: projectId, url: BASE_URL, httpOnly: true },
    ]);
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

  test("test case library", async ({ page }) => {
    await page.goto("/tests/cases");
    await expect(page.getByRole("table", { name: "Test cases" })).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Folders" }).getByRole("link", { name: /^Payment / })).toBeVisible();
    await capture(page, "test-cases");
  });

  test("test case", async ({ page }) => {
    const [demoCase] = await api.searchCases(workspaceId, projectId, DEMO.caseTitle);
    if (!demoCase) {
      throw new Error(`The demo case "${DEMO.caseTitle}" is missing. Run \`pnpm db:seed\` first.`);
    }
    await page.goto(`/tests/cases/${demoCase.key}`);
    await page.getByRole("tab", { name: /^Steps/ }).click();
    await expect(page.getByRole("listitem", { name: "Step 1", exact: true })).toBeVisible();
    await capture(page, "test-case");

    await page.getByRole("tab", { name: /^History/ }).click();
    await expect(page.getByText(/^Changes from v\d+ to v\d+\.$/)).toBeVisible();
    await capture(page, "test-case-history");
  });

  // The agents service runs in replay mode (see web-servers.ts): recorded
  // outputs, no model, and the tiny-shop fixture instead of a clone.
  test("AI Studio review", async ({ page }) => {
    await page.goto("/ai-studio");
    const form = page.getByRole("form", { name: "Requirement" });
    await form.getByLabel("Title").fill("Daily transfer limit");
    await form
      .getByLabel("Requirement or user story")
      .fill("As an account holder I can transfer up to 5,000.00 per day, so a stolen session cannot empty my account.");
    await form.getByLabel("Acceptance criteria").fill("Amounts have at most two decimal places\nA refused transfer shows the remaining limit");
    await form.getByRole("button", { name: "Generate test cases" }).click();
    const heading = page.getByRole("heading", { name: /test cases proposed$/ });
    await expect(heading).toBeVisible({ timeout: 20_000 });
    await page.getByTestId("generated-case").nth(1).getByRole("checkbox").uncheck();
    await scrollToTop(page, heading);
    await capture(page, "ai-studio-review");
  });

  test("AI Studio document", async ({ page }) => {
    await page.goto("/ai-studio");
    await page.getByRole("tab", { name: "Documentation" }).click();
    const form = page.getByRole("form", { name: "Test document" });
    await form.getByLabel("Document").selectOption({ label: "Release test report" });
    await form.getByLabel("Title").fill("Checkout 3.2 release");
    await form
      .getByLabel("What it covers")
      .fill("Release 3.2 of checkout: Pix, coupons and the new address form. 212 cases run, 3 open defects.");
    await form.getByRole("button", { name: "Write the document" }).click();
    const document = page.getByTestId("doc-markdown");
    await expect(document.getByRole("heading", { level: 1 })).toBeVisible({ timeout: 20_000 });
    await scrollToTop(page, page.getByRole("button", { name: "Copy Markdown" }), 120);
    await capture(page, "ai-studio-document");
  });

  test("Repo Quality dashboard", async ({ page }) => {
    await page.goto("/repo-quality");
    const form = page.getByRole("form", { name: "Repository to audit" });
    await form.getByLabel("GitHub repository").fill("https://github.com/acme-qa/tiny-shop");
    await form.getByRole("button", { name: "Audit repository" }).click();
    const measured = page.getByTestId("measured-facts");
    await expect(measured).toBeVisible({ timeout: 30_000 });
    await expect(page.getByTestId("reliability-score")).toBeVisible();
    await scrollToTop(page, measured);
    await capture(page, "repo-quality-measured");
    await scrollToTop(page, page.getByTestId("ai-assessment"));
    await capture(page, "repo-quality-assessment");
  });
});
