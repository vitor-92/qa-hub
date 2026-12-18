import { expect, test } from "../../support/fixtures";

/**
 * Replay mode reads the bundled tiny-shop fixture instead of cloning, so the
 * URL below is never fetched, and qa-analyze measures the fixture for real.
 */
const REPOSITORY = "https://github.com/acme-e2e/tiny-shop";

test.describe("Repo Quality", () => {
  test("an audit shows measured facts apart from the AI's findings", { tag: "@smoke" }, async ({
    page,
    project,
    repoQualityPage,
  }) => {
    test.info().annotations.push({ type: "project", description: project.key });
    await repoQualityPage.goto();
    await repoQualityPage.audit(REPOSITORY, "main");

    await expect(repoQualityPage.progress).toBeVisible();
    await expect(page).toHaveURL(/\/repo-quality\?run=/);

    await expect(repoQualityPage.measured).toBeVisible({ timeout: 20_000 });
    await expect(repoQualityPage.measured).toContainText("Measured");
    await expect(repoQualityPage.measured.getByRole("table")).toContainText("Unit");
    await expect(repoQualityPage.measured).toContainText(/qa-analyze \d+\.\d+\.\d+/);

    await expect(repoQualityPage.assessed).toContainText("Assessed by AI");
    await expect(repoQualityPage.score).toHaveText("Reliability 25/100");
    await expect(repoQualityPage.findings).toHaveCount(8);
    await expect(repoQualityPage.findings.getByText("Refund logic has no tests", { exact: true })).toBeVisible();
    await expect(repoQualityPage.assessed.getByRole("heading", { name: "Flaky tests" })).toBeVisible();

    const history = page.getByRole("region", { name: "Recent runs" });
    await expect(history.getByText("Score 25")).toBeVisible();
    await expect(page.getByRole("region", { name: "Score trend" })).toContainText("1 audit of acme-e2e/tiny-shop");
  });

  test("an audit leads to a test plan and to test cases", async ({ page, project, repoQualityPage }) => {
    test.info().annotations.push({ type: "project", description: project.key });
    await repoQualityPage.goto();
    await repoQualityPage.audit(REPOSITORY);
    await expect(repoQualityPage.score).toBeVisible({ timeout: 20_000 });

    await repoQualityPage.planButton.click();
    await expect(repoQualityPage.plan).toBeVisible({ timeout: 20_000 });
    await expect(repoQualityPage.plan).toContainText("Milestone 1");
    await expect(repoQualityPage.plan).toContainText("Risk today");

    await repoQualityPage.designButton.click();
    await expect(repoQualityPage.designRun.getByTestId("generated-case")).toHaveCount(7, { timeout: 20_000 });
    await expect(page.getByRole("checkbox", { name: "Save “Refund on day 30 after delivery is accepted”" })).toBeChecked();
  });

  test("the form refuses repositories outside GitHub", async ({ page, repoQualityPage }) => {
    await repoQualityPage.goto();
    await repoQualityPage.audit("https://gitlab.com/acme/shop");
    await expect(repoQualityPage.form.getByText("Enter a GitHub repository URL")).toBeVisible();
    await expect(page).toHaveURL(/\/repo-quality$/);
  });
});
