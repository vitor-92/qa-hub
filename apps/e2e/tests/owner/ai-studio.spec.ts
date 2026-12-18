import { expect, test } from "../../support/fixtures";

/**
 * The agents service runs in replay mode (see web-servers.ts): every run
 * plays back a recorded output, so the cases below are always the same.
 */
const FIRST_CASE = "Amounts at the lower bound and with one or two decimal places are accepted and debited exactly";

test.describe("AI Studio", () => {
  test("an owner generates cases, drops one and saves the rest to a folder", { tag: "@smoke" }, async ({
    page,
    api,
    workspace,
    project,
    aiStudioPage,
    libraryPage,
  }) => {
    await api.createFolder(workspace.id, project.id, "AI drafts");
    await aiStudioPage.goto();

    await aiStudioPage.generateCases(
      "Daily transfer limit",
      "As an account holder I can transfer up to 5,000.00 per day, so a stolen session cannot empty my account.",
      "Amounts need two decimal places at most\nThe remaining limit is shown when a transfer is refused",
    );

    await expect(aiStudioPage.progress).toBeVisible();
    await expect(page).toHaveURL(/\/ai-studio\?run=/);
    await expect(page.getByRole("heading", { name: "12 test cases proposed" })).toBeVisible();
    await expect(aiStudioPage.progress).toContainText("Done");
    await expect(aiStudioPage.cases).toHaveCount(12);

    await aiStudioPage.selection(FIRST_CASE).uncheck();
    await aiStudioPage.saveBar.getByLabel("Folder").selectOption({ label: "AI drafts" });
    await aiStudioPage.saveBar.getByRole("button", { name: "Save 11 test cases" }).click();

    await expect(aiStudioPage.savedNotice).toContainText("11 test cases saved to the library.");
    await expect(aiStudioPage.savedNotice.getByRole("link", { name: "CHK-T1", exact: true })).toBeVisible();

    await libraryPage.goto();
    await libraryPage.folder("AI drafts").click();
    await expect(libraryPage.folder("AI drafts")).toHaveAccessibleName("AI drafts (11 cases)");
    await expect(libraryPage.rows).toHaveCount(11);
    await expect(libraryPage.row(FIRST_CASE)).toHaveCount(0);
    await expect(libraryPage.rows.first().getByTestId("ai-badge")).toHaveText("AI");

    const [saved] = await api.searchCases(workspace.id, project.id, "Daily total of exactly 5,000.00");
    expect(saved).toBeDefined();
    await page.goto(`/tests/cases/${saved?.key ?? ""}`);
    await expect(page.getByRole("main").getByTestId("ai-badge")).toBeVisible();
  });

  test("a run's result is shown again from the recent runs", async ({ page, project, aiStudioPage }) => {
    test.info().annotations.push({ type: "project", description: project.key });
    await aiStudioPage.goto();
    await aiStudioPage.generateCases("Coupon stacking", "Shoppers can apply one coupon per order; a second one replaces the first.");
    await expect(page.getByRole("heading", { name: "12 test cases proposed" })).toBeVisible();

    await page.goto("/ai-studio");
    const recent = page.getByRole("region", { name: "Recent runs" });
    await recent.getByRole("link", { name: /Coupon stacking/ }).click();
    await expect(page).toHaveURL(/\/ai-studio\?run=/);
    await expect(page.getByRole("heading", { name: "12 test cases proposed" })).toBeVisible();
  });

  test("an owner writes a test document and gets its Markdown", async ({ page, project, aiStudioPage }) => {
    test.info().annotations.push({ type: "project", description: project.key });
    await aiStudioPage.goto();
    await page.getByRole("tab", { name: "Documentation" }).click();

    await aiStudioPage.docsForm.getByLabel("Document").selectOption({ label: "Release test report" });
    await aiStudioPage.docsForm.getByLabel("Title").fill("Checkout 3.2 release");
    await aiStudioPage.docsForm
      .getByLabel("What it covers")
      .fill("Release 3.2 of checkout: Pix, coupons and the new address form. 212 cases run, 3 open defects.");
    await aiStudioPage.docsForm.getByRole("button", { name: "Write the document" }).click();

    await expect(aiStudioPage.document.getByRole("heading", { level: 1 })).toBeVisible();
    await expect(page.getByRole("button", { name: "Copy Markdown" })).toBeVisible();

    const download = page.waitForEvent("download");
    await page.getByRole("button", { name: "Download .md" }).click();
    expect((await download).suggestedFilename()).toMatch(/\.md$/);

    // Saved to Docs, where it can be edited and published to Confluence.
    await page.getByRole("button", { name: "Save to Docs" }).click();
    await expect(page).toHaveURL(/\/docs\/[0-9a-f-]{36}$/);
    await expect(page.getByText("From AI Studio")).toBeVisible();
    await expect(page.getByText("Release test report", { exact: true }).first()).toBeVisible();
    await expect(page.getByTestId("document-preview").getByRole("heading", { level: 1 })).toBeVisible();
  });
});
