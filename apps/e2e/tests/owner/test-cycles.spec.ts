import { QaHubApi, type NewTestCase } from "../../support/api";
import { BASE_URL } from "../../support/env";
import { expect, test } from "../../support/fixtures";

/** A 1x1 PNG: small, but it passes the API's magic-byte check as an image. */
const SCREENSHOT = {
  name: "checkout-error.png",
  mimeType: "image/png",
  buffer: Buffer.from(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==",
    "base64",
  ),
};

const THREE_STEPS: NewTestCase["steps"] = [
  { action: "Add a T-shirt to the cart", expected_result: "The cart shows 1 item" },
  { action: "Choose Pix at checkout", expected_result: "A QR code is shown" },
  { action: "Pay in the bank sandbox", expected_result: "The order is confirmed" },
];

test.describe("Test cycles", () => {
  test.beforeEach(({ workspace, project }) => {
    test.info().annotations.push({ type: "workspace", description: `${workspace.name} / ${project.key}` });
  });

  test("an owner plans a cycle from a folder, executes a case with the keyboard and attaches a screenshot", {
    tag: "@smoke",
  }, async ({ page, api, workspace, project, cyclePage, player }) => {
    const checkout = await api.createFolder(workspace.id, project.id, "Checkout");
    const pix = await api.createFolder(workspace.id, project.id, "Pix", checkout.id);
    const payByPix = await api.createCase(workspace.id, project.id, {
      title: "Pay an order with a Pix QR code",
      folder_id: checkout.id,
      steps: THREE_STEPS,
    });
    await api.createCase(workspace.id, project.id, {
      title: "Pix code expires after 30 minutes",
      folder_id: pix.id,
      steps: [{ action: "Wait 30 minutes", expected_result: "The code is no longer accepted" }],
    });
    await api.createCase(workspace.id, project.id, { title: "Not in the checkout folder" });

    await cyclePage.gotoList();
    await expect(page.getByRole("heading", { name: "No test cycles yet" })).toBeVisible();
    await cyclePage.createCycle({ name: "Sprint 1 regression", environment: "staging", build: "1.0.0" });
    await expect(page).toHaveURL(/\/tests\/cycles\/CHK-C1$/);
    await expect(cyclePage.heading).toHaveText("CHK-C1 · Sprint 1 regression");

    // The folder brings its subfolder's case along; the case outside it stays out.
    await cyclePage.addFolder("Checkout", 2);
    await expect(cyclePage.notice("Added 2 cases.")).toBeVisible();
    await expect(cyclePage.rows).toHaveCount(2);
    await expect(cyclePage.row("Not in the checkout folder")).toHaveCount(0);
    await expect(cyclePage.progressBar).toHaveAccessibleName("Results: Not run 2");

    await cyclePage.row(payByPix.key).getByRole("link", { name: new RegExp(payByPix.key) }).click();
    await expect(player.heading).toHaveText(payByPix.title);
    await expect(player.step(1)).toHaveAccessibleName("Step 1, Not run");

    await test.step("mark the steps with p, f, the arrow key and s", async () => {
      await page.keyboard.press("p");
      await expect(player.step(1)).toHaveAccessibleName("Step 1, Passed");
      // Passing moves on to the next step.
      await expect(player.step(2)).toHaveAttribute("aria-current", "step");
      await page.keyboard.press("f");
      await expect(player.step(2)).toHaveAccessibleName("Step 2, Failed");
      await page.keyboard.press("ArrowDown");
      await expect(player.step(3)).toHaveAttribute("aria-current", "step");
      await page.keyboard.press("s");
      await expect(player.step(3)).toHaveAccessibleName("Step 3, Skipped");
      await expect(player.stepButton(2, "Failed")).toHaveAttribute("aria-pressed", "true");
    });

    await test.step("attach a screenshot through the file input", async () => {
      await player.fileInput.setInputFiles(SCREENSHOT);
      await expect(player.notice(`${SCREENSHOT.name} attached.`)).toBeVisible();
      await expect(player.thumbnail(SCREENSHOT.name)).toBeVisible();
    });

    await test.step("save the suggested overall result", async () => {
      await expect(player.suggestion).toHaveText("Steps suggest Failed.");
      await expect(player.result.getByRole("radio", { name: "Failed" })).toHaveAttribute("aria-checked", "true");
      await page.getByLabel("Comment").fill("The QR code never showed up.");
      await player.saveButton.click();
      await expect(player.notice("Result saved: Failed.")).toBeVisible();
      await expect(player.createJiraButton).toBeDisabled();
    });

    await cyclePage.goto("CHK-C1");
    await expect(cyclePage.progressBar).toHaveAccessibleName("Results: Failed 1, Not run 1");
    await expect(cyclePage.row(payByPix.key)).toContainText("Failed");
    await expect(cyclePage.summary).toContainText("50%");
  });

  test("a tester executes a case but cannot plan cycles", async ({ api, browser, workspace, project, createUser }) => {
    const tester = await createUser("Tester");
    await api.addMember(workspace.id, tester.email, "tester");
    const testCase = await api.createCase(workspace.id, project.id, {
      title: "Guest checkout with a saved address",
      steps: THREE_STEPS,
    });
    const cycle = await api.createCycle(workspace.id, project.id, "Tester run");
    await api.addToCycle(workspace.id, project.id, cycle.key, [testCase.id]);

    const context = await browser.newContext({ baseURL: BASE_URL, locale: "en-US" });
    try {
      await new QaHubApi(context.request).login(tester.email, tester.password);
      await context.addCookies([{ name: "qa_workspace", value: workspace.id, url: BASE_URL, httpOnly: true }]);
      const page = await context.newPage();

      await page.goto("/tests/cycles");
      await expect(page.getByRole("table", { name: "Test cycles of the project" })).toContainText("Tester run");
      await expect(page.getByRole("button", { name: "New cycle" })).toHaveCount(0);
      const create = await page.request.post(`/api/v1/workspaces/${workspace.id}/projects/${project.id}/cycles`, {
        data: { name: "Not allowed" },
      });
      expect(create.status()).toBe(403);

      await page.goto(`/tests/cycles/${cycle.key}`);
      await expect(page.getByRole("button", { name: "Add cases" })).toHaveCount(0);
      await page.getByRole("link", { name: "Start executing" }).click();
      await expect(page.getByRole("heading", { level: 1 })).toHaveText(testCase.title);

      const steps = page.getByRole("region", { name: "Steps" });
      for (const position of [1, 2, 3]) {
        await page.keyboard.press("p");
        await expect(steps.getByRole("listitem", { name: `Step ${position}, Passed` })).toBeVisible();
      }
      await expect(page.getByText(/^Steps suggest /)).toHaveText("Steps suggest Passed.");
      await page.getByRole("button", { name: "Save result", exact: true }).click();
      await expect(page.getByRole("main").getByRole("status").filter({ hasText: "Result saved: Passed." })).toBeVisible();
    } finally {
      await context.close();
    }
  });
});
