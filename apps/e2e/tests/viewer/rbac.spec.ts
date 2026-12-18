import { expect, test } from "../../support/fixtures";

test.describe("Viewer permissions", () => {
  test("a viewer sees the members but none of the management actions", { tag: "@smoke" }, async ({
    page,
    run,
    membersPage,
  }) => {
    await membersPage.goto();

    await expect(membersPage.table).toBeVisible();
    await expect(membersPage.row(run.owner.name)).toContainText("Owner");
    await expect(membersPage.readOnlyNotice).toBeVisible();
    await expect(membersPage.addButton).toHaveCount(0);
    await expect(page.getByRole("combobox")).toHaveCount(0);
    await expect(page.getByRole("button", { name: /^Remove / })).toHaveCount(0);
    // Leaving is always possible, so that is the only action on the page.
    await expect(page.getByRole("button", { name: `Leave ${run.sharedWorkspace.name}` })).toBeVisible();
  });

  test("a viewer sees the projects but cannot create, edit or archive them", async ({ page, projectsPage }) => {
    await projectsPage.goto();

    await expect(projectsPage.readOnlyNotice).toBeVisible();
    await expect(projectsPage.createButton).toHaveCount(0);
    await expect(page.getByRole("button", { name: /^(Edit|Archive|Restore) / })).toHaveCount(0);
  });

  test("the API refuses a viewer's management calls with 403", async ({ page, run }) => {
    const workspacePath = `/api/v1/workspaces/${run.sharedWorkspace.id}`;

    const createProject = await page.request.post(`${workspacePath}/projects`, {
      data: { key: "HACK", name: "Not allowed" },
    });
    const addMember = await page.request.post(`${workspacePath}/members`, {
      data: { email: run.viewer.email, role: "admin" },
    });
    const promoteSelf = await page.request.patch(`${workspacePath}/members/${run.viewer.id}`, {
      data: { role: "owner" },
    });
    const removeOwner = await page.request.delete(`${workspacePath}/members/${run.owner.id}`);

    for (const response of [createProject, addMember, promoteSelf, removeOwner]) {
      expect(response.status(), response.url()).toBe(403);
      expect(await response.json()).toMatchObject({ error: { code: "forbidden" } });
    }
  });
});
