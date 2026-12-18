import { expect, test } from "../../support/fixtures";
import { uniqueId } from "../../support/users";

test.describe("Workspaces", () => {
  test("a workspace created from the switcher becomes the active one", async ({ page, shell }) => {
    const name = `Payments Squad ${uniqueId()}`;
    await page.goto("/");

    await shell.createWorkspace(name);

    await expect(shell.switcherDialog).toBeHidden();
    await expect(shell.workspaceSwitcher).toContainText(name);
    await expect(page.getByText(`An overview of quality in ${name}.`)).toBeVisible();
  });

  test("switching workspace updates the dashboard and its counts", async ({ api, page, shell }) => {
    const busy = await api.createWorkspace(`Busy ${uniqueId()}`);
    await api.createProject(busy.id, "WEB", "Web");
    await api.createProject(busy.id, "APP", "App");
    await page.goto("/");

    await shell.switchTo(busy.name);

    await expect(page.getByText(`An overview of quality in ${busy.name}.`)).toBeVisible();
    // Each stat is a <dt> label followed by its <dd> value.
    const projectsValue = page.getByRole("term").filter({ hasText: "Active projects" }).locator("xpath=following-sibling::dd[1]");
    await expect(projectsValue).toHaveText("2");
  });
});
