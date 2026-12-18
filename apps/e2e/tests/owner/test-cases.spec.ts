import { readFile } from "node:fs/promises";

import { expect, test } from "../../support/fixtures";

test.describe("Test case library", () => {
  test.beforeEach(({ workspace, project }) => {
    test.info().annotations.push({ type: "workspace", description: `${workspace.name} / ${project.key}` });
  });

  test("an owner creates a folder and a case with three steps in it", { tag: "@smoke" }, async ({
    page,
    libraryPage,
    casePage,
  }) => {
    await libraryPage.goto();
    await expect(page.getByRole("heading", { name: "No test cases yet" })).toBeVisible();

    await libraryPage.createFolder("Payments");
    await expect(libraryPage.notice("Folder Payments created.")).toBeVisible();
    await libraryPage.createFolder("Pix", "Payments");
    await expect(libraryPage.folder("Pix")).toBeVisible();

    await libraryPage.folder("Pix").click();
    await expect(libraryPage.folder("Pix")).toHaveAttribute("aria-current", "page");
    await libraryPage.newCaseLink.click();
    await expect(page).toHaveURL(/\/tests\/cases\/new\?folder=/);
    await expect(casePage.field("Folder")).toHaveValue(/.+/);

    await casePage.field("Title").fill("Pay an order with a Pix QR code");
    await casePage.field("Priority").selectOption({ label: "High" });
    await casePage.fillStep(1, { action: "Add a T-shirt to the cart", expected: "The cart shows 1 item" });
    await casePage.addStepButton.click();
    await casePage.fillStep(2, { action: "Choose Pix at checkout", expected: "A QR code is shown" });
    await casePage.addStepButton.click();
    await casePage.fillStep(3, { action: "Pay in the bank sandbox", expected: "The order is confirmed" });
    await casePage.createButton.click();

    await expect(page).toHaveURL(/\/tests\/cases\/CHK-T1$/);
    await expect(casePage.heading).toHaveText("Pay an order with a Pix QR code");
    await expect(page.getByRole("navigation", { name: "Location" })).toContainText("Payments");
    await expect(casePage.tab("Steps")).toHaveText("Steps3");

    await casePage.tab("Steps").click();
    await expect(casePage.step(2).getByLabel("Action")).toHaveValue("Choose Pix at checkout");

    await page.getByRole("navigation", { name: "Location" }).getByRole("link", { name: "Test cases" }).click();
    await libraryPage.folder("Payments").click();
    // Subfolders are included, so the case filed under Pix shows here too.
    await expect(libraryPage.row("CHK-T1")).toContainText("3 steps");
    await expect(libraryPage.folder("Payments")).toHaveAccessibleName("Payments (1 case)");
  });

  test("editing a case saves a new version that the history can compare", async ({
    page,
    api,
    workspace,
    project,
    casePage,
  }) => {
    const created = await api.createCase(workspace.id, project.id, {
      title: "Refund a cancelled order",
      steps: [{ action: "Cancel the order", expected_result: "The order is cancelled" }],
    });
    await casePage.goto(created.key);
    await expect(page.getByText(/^Version 1 ·/)).toBeVisible();

    await casePage.field("Title").fill("Refund a cancelled order to the original card");
    await expect(page.getByText("Unsaved changes")).toBeVisible();
    await casePage.tab("Steps").click();
    await casePage.step(1).getByRole("button", { name: "Add a step after step 1" }).click();
    await casePage.fillStep(2, { action: "Open the refund e-mail", expected: "It names the card" });
    await casePage.saveButton.click();

    await expect(casePage.notice("Saved as version 2.")).toBeVisible();
    await expect(casePage.heading).toHaveText("Refund a cancelled order to the original card");

    await casePage.tab("History").click();
    const history = casePage.panel("History");
    await expect(history.getByRole("row", { name: /^v2 Current/ })).toContainText("Edited");
    await expect(history.getByRole("row", { name: /^v1/ })).toContainText("Created");
    await expect(history.getByText("Changes from v1 to v2.")).toBeVisible();
    const titleChange = history.getByRole("row", { name: /^Title/ });
    await expect(titleChange).toContainText("Refund a cancelled order");
    await expect(titleChange).toContainText("Refund a cancelled order to the original card");
    await expect(history.getByRole("region", { name: "Steps" })).toContainText("Open the refund e-mail");
  });

  test("the list filters by priority and searches by key or title", async ({
    page,
    api,
    workspace,
    project,
    libraryPage,
  }) => {
    const cases = [
      { title: "Checkout with an expired card is refused", priority: "critical" as const },
      { title: "Coupon code is applied once", priority: "low" as const },
      { title: "Checkout total includes shipping", priority: "critical" as const },
    ];
    for (const testCase of cases) {
      await api.createCase(workspace.id, project.id, testCase);
    }
    await libraryPage.goto();
    await expect(libraryPage.rows).toHaveCount(3);

    await libraryPage.filter("Priority", "Critical");
    await expect(page).toHaveURL(/priority=critical/);
    await expect(libraryPage.rows).toHaveCount(2);
    await expect(libraryPage.row("Coupon code")).toHaveCount(0);

    await libraryPage.searchFor("shipping");
    await expect(page).toHaveURL(/q=shipping/);
    await expect(libraryPage.rows).toHaveCount(1);
    await expect(libraryPage.row("Checkout total includes shipping")).toBeVisible();

    // The URL keeps the filters, so a reload shows the same list.
    await page.reload();
    await expect(libraryPage.search).toHaveValue("shipping");
    await expect(libraryPage.rows).toHaveCount(1);

    await page.getByRole("button", { name: "Clear filters" }).click();
    await expect(libraryPage.rows).toHaveCount(3);
    await libraryPage.searchFor("CHK-T2");
    await expect(libraryPage.rows).toHaveCount(1);
    await expect(libraryPage.row("Coupon code is applied once")).toBeVisible();
  });

  test("selected cases move to a folder in one bulk edit", async ({ api, workspace, project, libraryPage }) => {
    await api.createFolder(workspace.id, project.id, "Regression");
    const first = await api.createCase(workspace.id, project.id, { title: "Search finds a product by SKU" });
    const second = await api.createCase(workspace.id, project.id, { title: "Search suggests while typing" });
    await api.createCase(workspace.id, project.id, { title: "Home page lists offers" });
    await libraryPage.goto();

    await libraryPage.select(first.key);
    await libraryPage.select(second.key);
    await expect(libraryPage.bulkBar).toContainText("2 cases selected");
    await libraryPage.bulkMoveTo("Regression");

    await expect(libraryPage.notice("2 cases updated.")).toBeVisible();
    await expect(libraryPage.bulkBar).toBeHidden();
    await expect(libraryPage.folder("Regression")).toHaveAccessibleName("Regression (2 cases)");

    await libraryPage.folder("Regression").click();
    await expect(libraryPage.rows).toHaveCount(2);
    await expect(libraryPage.row("Home page lists offers")).toHaveCount(0);
  });

  test("the library is exported to CSV, and an edited file is imported back after a dry run", async ({
    page,
    api,
    workspace,
    project,
    libraryPage,
  }) => {
    const existing = await api.createCase(workspace.id, project.id, {
      title: "Guest checkout asks for an e-mail",
      priority: "medium",
      steps: [{ action: "Start checkout as a guest", expected_result: "The e-mail field is required" }],
    });
    await libraryPage.goto();
    await libraryPage.importExportButton.click();
    const dialog = page.getByRole("dialog", { name: "Import and export" });

    const downloadPromise = page.waitForEvent("download");
    await dialog.getByRole("link", { name: "Download CSV" }).click();
    const download = await downloadPromise;
    expect(download.suggestedFilename()).toBe("CHK-test-cases.csv");
    const exported = await readFile(await download.path(), "utf8");
    expect(exported).toContain("Key,Folder,Title,Objective,Precondition,Priority");
    expect(exported).toContain(`${existing.key},,Guest checkout asks for an e-mail`);

    const fileInput = dialog.getByLabel("Choose a CSV file");

    await test.step("a file with a bad row is refused with the row and column", async () => {
      await fileInput.setInputFiles({
        name: "bad.csv",
        mimeType: "text/csv",
        buffer: Buffer.from("Title,Priority\nGift wrap is offered,high\nGift card pays part of the order,urgent\n"),
      });
      await dialog.getByRole("button", { name: "Check file" }).click();
      await expect(dialog.getByRole("alert")).toHaveText(/The file has 1 problem/);
      const problems = dialog.getByRole("table", { name: "Problems found in the file" });
      await expect(problems.getByRole("row", { name: /^3 Priority/ })).toContainText('"urgent" is not one of');
      await expect(dialog.getByRole("button", { name: /^Import \d+ case/ })).toHaveCount(0);
    });

    await test.step("the exported file, edited, previews its changes and is imported", async () => {
      const edited =
        exported.trimEnd().replace("Guest checkout asks for an e-mail", "Guest checkout requires a valid e-mail") +
        "\n,Promotions/Gift cards,Gift card pays part of the order,,,high,ready,functional,manual,gift-card,Apply a gift card,R$ 50 card,The total drops by R$ 50,\n" +
        ",,,,,,,,,,Pay the rest with Pix,,The order is confirmed,\n";
      await fileInput.setInputFiles({ name: "edited.csv", mimeType: "text/csv", buffer: Buffer.from(edited) });
      await dialog.getByRole("button", { name: "Check file" }).click();

      await expect(dialog.getByText("Ready to import: 1 new, 1 updated, 0 unchanged, 2 new folders.")).toBeVisible();
      const preview = dialog.getByRole("table", { name: "What the import will do" });
      await expect(preview.getByRole("row").filter({ hasText: existing.key })).toContainText("Update");
      await expect(preview.getByRole("row").filter({ hasText: "Gift card pays" })).toContainText("New");

      await dialog.getByRole("button", { name: "Import 2 cases" }).click();
      await expect(libraryPage.notice("Import done: 1 new, 1 updated, 2 new folders.")).toBeVisible();
    });

    await expect(libraryPage.row("Guest checkout requires a valid e-mail")).toBeVisible();
    await expect(libraryPage.row("Gift card pays part of the order")).toContainText("2 steps");
    await expect(libraryPage.folder("Gift cards")).toBeVisible();
  });
});
