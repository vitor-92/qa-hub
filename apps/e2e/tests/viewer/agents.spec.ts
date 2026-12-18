import { expect, test } from "../../support/fixtures";

test.describe("AI runs as a viewer", () => {
  test("a viewer sees AI Studio and Repo Quality without the forms", async ({ page }) => {
    await page.goto("/ai-studio");
    await expect(page.getByText("Your role can see past runs but not start new ones.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Generate test cases" })).toHaveCount(0);

    await page.goto("/repo-quality");
    await expect(page.getByText("Your role can see past audits but not start new ones.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Audit repository" })).toHaveCount(0);
  });

  test("the API refuses to start a run for a viewer", async ({ page, run }) => {
    const response = await page.request.post(`/api/v1/workspaces/${run.sharedWorkspace.id}/agent-runs`, {
      data: {
        task: "generate-test-cases",
        input: { requirement: "Shoppers can apply one coupon per order." },
      },
    });
    expect(response.status()).toBe(403);
    expect(await response.json()).toMatchObject({ error: { code: "forbidden" } });

    const list = await page.request.get(`/api/v1/workspaces/${run.sharedWorkspace.id}/agent-runs`);
    expect(list.status()).toBe(200);
  });
});
