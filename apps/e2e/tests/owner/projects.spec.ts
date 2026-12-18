import { expect, test } from "../../support/fixtures";

test.describe("Projects", () => {
  test.beforeEach(async ({ workspace, projectsPage }) => {
    test.info().annotations.push({ type: "workspace", description: workspace.name });
    await projectsPage.goto();
  });

  test("an owner creates a project and sees it among the active projects", { tag: "@smoke" }, async ({
    projectsPage,
  }) => {
    await projectsPage.create({ key: "chk", name: "Checkout", description: "Cart and payment" });

    await expect(projectsPage.status).toHaveText("Project CHK created.");
    const row = projectsPage.row(projectsPage.activeTable, "Checkout");
    await expect(row).toContainText("CHK");
    await expect(row).toContainText("Cart and payment");
    // The form is ready for the next project.
    await expect(projectsPage.keyInput).toHaveValue("");
  });

  const invalidKeys = [
    { key: "2FA", message: "Start the key with a letter." },
    { key: "A", message: "Use between 2 and 10 characters." },
    { key: "QA-1", message: "Use only letters A to Z and digits." },
  ];

  test("an invalid key is explained next to the field and nothing is created", async ({ page, projectsPage }) => {
    for (const { key, message } of invalidKeys) {
      await test.step(`key ${key}`, async () => {
        await projectsPage.keyInput.fill(key);
        await projectsPage.nameInput.fill("Two factor");
        await projectsPage.createButton.click();

        await expect(projectsPage.keyInput).toHaveAttribute("aria-invalid", "true");
        await expect(projectsPage.keyInput).toHaveAccessibleDescription(message);
        await expect(projectsPage.keyInput).toBeFocused();
      });
    }
    await expect(projectsPage.activeTable).toBeHidden();
    await expect(page.getByText("No active projects yet.")).toBeVisible();
  });

  test("a key already used in the workspace is refused by the API", async ({ api, workspace, page, projectsPage }) => {
    await api.createProject(workspace.id, "API", "Public API");
    await page.reload();

    await projectsPage.create({ key: "API", name: "Another API" });

    await expect(projectsPage.error).toHaveText("Another project in this workspace already uses this key.");
    await expect(projectsPage.activeTable.getByRole("row")).toHaveCount(2);
  });

  test("a project is renamed, archived and restored", async ({ api, workspace, page, projectsPage }) => {
    await api.createProject(workspace.id, "MOB", "Mobile");
    await page.reload();

    await projectsPage.rename("Mobile", "MOB", "Mobile App");
    await expect(projectsPage.status).toHaveText("Project MOB updated.");
    await expect(projectsPage.row(projectsPage.activeTable, "Mobile App")).toBeVisible();

    await projectsPage.archive("Mobile App");
    await expect(projectsPage.status).toHaveText("Project MOB archived.");
    await expect(projectsPage.row(projectsPage.archivedTable, "Mobile App")).toBeVisible();
    await expect(projectsPage.activeTable).toBeHidden();

    await projectsPage.restore("Mobile App");
    await expect(projectsPage.status).toHaveText("Project MOB restored.");
    await expect(projectsPage.row(projectsPage.activeTable, "Mobile App")).toBeVisible();
    await expect(projectsPage.archivedTable).toBeHidden();
  });
});
