import { expect, test } from "../../support/fixtures";

test.describe("Reports", () => {
  test("the cycle report charts the results and the flaky tab explains the rule", async ({
    page,
    api,
    workspace,
    project,
  }) => {
    const cases = await Promise.all(
      ["Pay with Pix", "Pay with a card", "Pay with a boleto"].map((title) =>
        api.createCase(workspace.id, project.id, { title, priority: "high" }),
      ),
    );
    const cycle = await api.createCycle(workspace.id, project.id, "Payments smoke");
    await api.addToCycle(workspace.id, project.id, cycle.key, cases.map((testCase) => testCase.id));
    const executions = await api.executions(workspace.id, project.id, cycle.key);
    for (const execution of executions) {
      const status = execution.case_title === "Pay with a boleto" ? "failed" : "passed";
      await api.recordResult(workspace.id, project.id, execution.id, status);
    }

    await page.goto("/tests/reports");
    const tabs = page.getByRole("navigation", { name: "Reports" });
    await expect(tabs.getByRole("link", { name: "Cycle report" })).toHaveAttribute("aria-current", "page");
    await expect(page.getByRole("img", { name: new RegExp(`^Results per day in ${cycle.key}`) })).toBeVisible();
    const problems = page.locator("section").filter({ has: page.getByRole("heading", { name: "Failed and blocked" }) });
    await expect(problems).toContainText("Pay with a boleto");

    // The numbers behind the chart are one click away.
    await page.getByText("Show data").first().click();
    await expect(page.getByRole("table", { name: `Results per day in ${cycle.key}` })).toBeVisible();

    await tabs.getByRole("link", { name: "Flaky tests" }).click();
    await expect(page).toHaveURL(/tab=flaky/);
    await expect(page.getByRole("heading", { name: "No flaky cases" })).toBeVisible();
    await expect(page.getByText(/^Over the last 10 passed or failed attempts/)).toBeVisible();
  });
});
