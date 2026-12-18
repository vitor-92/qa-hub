import type { Locator, Page } from "@playwright/test";

/** Repo Quality: audit a GitHub repository, then plan or design the missing tests. */
export class RepoQualityPage {
  readonly form: Locator;
  readonly progress: Locator;
  readonly measured: Locator;
  readonly assessed: Locator;
  readonly findings: Locator;
  readonly score: Locator;
  readonly planButton: Locator;
  readonly designButton: Locator;
  readonly plan: Locator;
  readonly designRun: Locator;

  constructor(private readonly page: Page) {
    this.form = page.getByRole("form", { name: "Repository to audit" });
    this.progress = page.getByTestId("run-progress").first();
    this.measured = page.getByTestId("measured-facts");
    this.assessed = page.getByTestId("ai-assessment");
    this.findings = page.getByTestId("audit-finding");
    this.score = page.getByTestId("reliability-score");
    this.planButton = page.getByRole("button", { name: "Generate test plan" });
    this.designButton = page.getByRole("button", { name: "Design test cases" });
    this.plan = page.getByTestId("test-plan");
    this.designRun = page.getByTestId("design-run");
  }

  async goto(): Promise<void> {
    await this.page.goto("/repo-quality");
  }

  async audit(url: string, ref = ""): Promise<void> {
    await this.form.getByLabel("GitHub repository").fill(url);
    if (ref) {
      await this.form.getByLabel("Branch, tag or commit").fill(ref);
    }
    await this.form.getByRole("button", { name: "Audit repository" }).click();
  }
}
