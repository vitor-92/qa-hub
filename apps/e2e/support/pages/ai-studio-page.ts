import type { Locator, Page } from "@playwright/test";

/** AI Studio: a requirement in, test cases or a test document out. */
export class AiStudioPage {
  readonly requirementForm: Locator;
  readonly docsForm: Locator;
  readonly progress: Locator;
  readonly cases: Locator;
  readonly saveBar: Locator;
  readonly savedNotice: Locator;
  readonly document: Locator;

  constructor(private readonly page: Page) {
    this.requirementForm = page.getByRole("form", { name: "Requirement" });
    this.docsForm = page.getByRole("form", { name: "Test document" });
    this.progress = page.getByTestId("run-progress");
    this.cases = page.getByTestId("generated-case");
    this.saveBar = page.getByRole("main").locator("div.sticky");
    this.savedNotice = page.getByRole("status").filter({ hasText: "saved to the library" });
    this.document = page.getByTestId("doc-markdown");
  }

  async goto(): Promise<void> {
    await this.page.goto("/ai-studio");
  }

  async generateCases(title: string, story: string, criteria = ""): Promise<void> {
    await this.requirementForm.getByLabel("Title").fill(title);
    await this.requirementForm.getByLabel("Requirement or user story").fill(story);
    if (criteria) {
      await this.requirementForm.getByLabel("Acceptance criteria").fill(criteria);
    }
    await this.requirementForm.getByRole("button", { name: "Generate test cases" }).click();
  }

  /** The checkbox that keeps a generated case in the selection. */
  selection(title: string): Locator {
    return this.page.getByRole("checkbox", { name: `Save “${title}”` });
  }
}
