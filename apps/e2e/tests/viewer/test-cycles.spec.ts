import { expect, test } from "../../support/fixtures";

test.describe("Viewer and test cycles", () => {
  test("a viewer follows a cycle and an execution but cannot record results", async ({
    page,
    run,
    cyclePage,
    player,
  }) => {
    await cyclePage.goto(run.sharedCycle.key);

    await expect(cyclePage.row(run.sharedCase.key)).toBeVisible();
    await expect(cyclePage.addCasesButton).toHaveCount(0);
    await expect(cyclePage.startLink).toHaveCount(0);
    await expect(page.getByRole("button", { name: /^(Edit cycle|Archive)$/ })).toHaveCount(0);
    await expect(page.getByRole("checkbox")).toHaveCount(0);

    await cyclePage.row(run.sharedCase.key).getByRole("link", { name: new RegExp(run.sharedCase.key) }).click();
    await expect(player.heading).toHaveText(run.sharedCase.title);
    await expect(player.readOnlyNotice).toBeVisible();
    await expect(player.stepButton(1, "Passed")).toBeDisabled();
    await expect(player.saveButton).toHaveCount(0);

    // The shortcuts do nothing either.
    await page.keyboard.press("p");
    await expect(player.step(1)).toHaveAccessibleName("Step 1, Not run");
  });

  test("the API refuses a viewer's results, evidence and cycle changes with 403", async ({ page, run }) => {
    const project = `/api/v1/workspaces/${run.sharedWorkspace.id}/projects/${run.sharedProject.id}`;
    const execution = `${project}/executions/${run.sharedCycle.executionId}`;

    const step = await page.request.put(`${execution}/steps/1`, { data: { status: "passed" } });
    const result = await page.request.patch(`${execution}/result`, { data: { status: "passed" } });
    const evidence = await page.request.post(`${execution}/evidence`, {
      multipart: { file: { name: "shot.png", mimeType: "image/png", buffer: Buffer.from("not really") } },
    });
    const cycle = await page.request.post(`${project}/cycles`, { data: { name: "Not allowed" } });

    for (const response of [step, result, evidence, cycle]) {
      expect(response.status(), response.url()).toBe(403);
    }
  });
});
