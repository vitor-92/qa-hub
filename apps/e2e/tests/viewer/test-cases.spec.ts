import { expect, test } from "../../support/fixtures";

test.describe("Viewer and the test case library", () => {
  test("a viewer reads the library and a case but sees no way to change them", { tag: "@smoke" }, async ({
    page,
    run,
    libraryPage,
    casePage,
  }) => {
    await libraryPage.goto();

    await expect(libraryPage.row(run.sharedCase.title)).toBeVisible();
    await expect(libraryPage.newCaseLink).toHaveCount(0);
    await expect(libraryPage.newFolderButton).toHaveCount(0);
    await expect(page.getByRole("checkbox", { name: /^Select / })).toHaveCount(0);
    await expect(page.getByRole("button", { name: /^Actions for folder / })).toHaveCount(0);

    // Exporting is reading; importing is not offered.
    await libraryPage.importExportButton.click();
    const dialog = page.getByRole("dialog", { name: "Import and export" });
    await expect(dialog.getByRole("link", { name: "Download CSV" })).toBeVisible();
    await expect(dialog.getByLabel("Choose a CSV file")).toHaveCount(0);
    await dialog.getByRole("button", { name: "Close" }).click();

    await libraryPage.row(run.sharedCase.title).getByRole("link", { name: run.sharedCase.key }).click();
    await expect(casePage.heading).toHaveText(run.sharedCase.title);
    await expect(casePage.field("Title")).toBeDisabled();
    await expect(casePage.saveButton).toHaveCount(0);
    await expect(page.getByRole("button", { name: /^(Duplicate|Archive)$/ })).toHaveCount(0);
    await casePage.tab("History").click();
    await expect(page.getByRole("button", { name: /^Restore version/ })).toHaveCount(0);
  });

  test("the API refuses a viewer's changes to the library with 403", async ({ page, run }) => {
    const library = `/api/v1/workspaces/${run.sharedWorkspace.id}/projects/${run.sharedProject.id}`;

    const createCase = await page.request.post(`${library}/cases`, { data: { title: "Not allowed" } });
    const createFolder = await page.request.post(`${library}/folders`, { data: { name: "Not allowed" } });
    const archive = await page.request.post(`${library}/cases/${run.sharedCase.key}/archive`);
    const importCsv = await page.request.post(`${library}/cases/import`, {
      headers: { "Content-Type": "text/csv" },
      data: "Title\nNot allowed\n",
    });

    for (const response of [createCase, createFolder, archive, importCsv]) {
      expect(response.status(), response.url()).toBe(403);
    }
  });
});
