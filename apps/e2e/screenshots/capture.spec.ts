import path from "node:path";

import { expect, test, type Locator, type Page } from "@playwright/test";

import { ATLASSIAN_EMAIL, ATLASSIAN_TOKEN, QaHubApi } from "../support/api";
import { ATLASSIAN_URL, BASE_URL, REPO_ROOT } from "../support/env";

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
  /** The seeded cycle still in progress, with a failure that has a screenshot. */
  cycleName: "Release 2.3 smoke",
  failedCaseKey: "CHK-T23",
};

async function capture(page: Page, name: string): Promise<void> {
  // Webfonts must be in before the shot, or the text renders in a fallback face.
  await page.evaluate(async () => {
    await document.fonts.ready;
  });
  // The dev server's floating Next.js indicator is not part of the app.
  await page.addStyleTag({ content: "nextjs-portal { display: none !important; }" });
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

  async function demoCycleKey(): Promise<string> {
    const cycle = (await api.cycles(workspaceId, projectId)).find((candidate) => candidate.name === DEMO.cycleName);
    if (!cycle) {
      throw new Error(`The demo cycle "${DEMO.cycleName}" is missing. Run \`pnpm db:seed\` first.`);
    }
    return cycle.key;
  }

  test("test cycles", async ({ page }) => {
    await page.goto("/tests/cycles");
    await expect(page.getByRole("table", { name: "Test cycles of the project" })).toBeVisible();
    await capture(page, "test-cycles");
  });

  test("test cycle", async ({ page }) => {
    const key = await demoCycleKey();
    await page.goto(`/tests/cycles/${key}`);
    await expect(page.getByRole("table", { name: `Executions of ${key}` })).toBeVisible();
    await capture(page, "test-cycle");
  });

  test("execution player", async ({ page }) => {
    const key = await demoCycleKey();
    const execution = (await api.executions(workspaceId, projectId, key)).find(
      (candidate) => candidate.case_key === DEMO.failedCaseKey,
    );
    if (!execution) {
      throw new Error(`${DEMO.failedCaseKey} is missing from ${key}. Run \`pnpm db:seed\` first.`);
    }
    // Tall enough for the steps, the evidence and the defects in one shot. A
    // full-page shot would cut the rail, which is as tall as the viewport.
    await page.setViewportSize({ width: 1440, height: 1480 });
    await page.goto(`/tests/cycles/${key}/executions/${execution.id}`);
    const thumbnail = page.getByRole("button", { name: /^View pix-countdown-frozen/ });
    await expect(thumbnail).toBeVisible();
    await expect(thumbnail.locator("img")).toHaveJSProperty("complete", true);
    await capture(page, "execution-player");
  });

  test("reports", async ({ page }) => {
    const key = await demoCycleKey();
    await page.goto(`/tests/reports?tab=cycle&cycle=${key}`);
    await expect(page.getByRole("img", { name: new RegExp(`^Results per day in ${key}`) })).toBeVisible();
    await capture(page, "report-cycle");

    await page.goto("/tests/reports?tab=trend");
    await expect(page.getByRole("img", { name: /^Pass rate per test cycle/ })).toBeVisible();
    await capture(page, "report-trend");

    await page.goto("/tests/reports?tab=flaky");
    await expect(page.getByRole("table", { name: "Flaky cases, most unstable first" })).toBeVisible();
    await capture(page, "report-flaky");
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

  /**
   * The demo workspace connected to the suite's mock Atlassian site, never a
   * real one. The API must run with INTEGRATIONS_ALLOW_INSECURE_BASE_URL=true,
   * as `web-servers.ts` starts it. The connection is removed afterwards.
   */
  test.describe("with the mock Atlassian site", () => {
    test.beforeEach(async ({ page }) => {
      const base = `/api/v1/workspaces/${workspaceId}/integrations`;
      const overview = (await (await page.request.get(base)).json()) as { atlassian: unknown };
      if (!overview.atlassian) {
        const connect = await page.request.post(`${base}/atlassian`, {
          data: { base_url: ATLASSIAN_URL, email: ATLASSIAN_EMAIL, api_token: ATLASSIAN_TOKEN },
        });
        expect(connect.status(), await connect.text()).toBe(201);
      }
      await api.configureProject(workspaceId, projectId);
    });

    test.afterEach(async ({ page }) => {
      await page.request.delete(`/api/v1/workspaces/${workspaceId}/integrations/atlassian`);
    });

    test("integrations", async ({ page }) => {
      await page.goto("/integrations");
      await expect(page.getByTestId("token-hint")).toBeVisible();
      await expect(page.locator('tr[data-project="CHK"]')).toContainText("PAY · Bug / Test");
      await capture(page, "integrations");
    });

    test("docs editor", async ({ page }) => {
      const documents = (await (await page.request.get(`/api/v1/workspaces/${workspaceId}/documents`)).json()) as {
        id: string;
        title: string;
      }[];
      const plan = documents.find((document) => document.title === "Release 2.3 test plan");
      if (!plan) {
        throw new Error("The seeded test plan is missing. Run `pnpm db:seed` first.");
      }
      const publish = await page.request.post(`/api/v1/workspaces/${workspaceId}/documents/${plan.id}/publish`, {
        data: { force: true },
      });
      expect(publish.status(), await publish.text()).toBe(200);
      await page.goto(`/docs/${plan.id}`);
      await expect(page.getByTestId("sync-status")).toContainText("Published");
      await expect(page.getByTestId("document-preview").getByRole("table").first()).toBeVisible();
      await capture(page, "docs-editor");
    });
  });
});
