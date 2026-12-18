import type { Locator, Page } from "@playwright/test";

/** Tests > Cycles: the list of cycles and one cycle with its executions. */
export class CyclePage {
  readonly heading: Locator;
  readonly newCycleButton: Locator;
  readonly list: Locator;
  readonly summary: Locator;
  /** The stacked progress bar; its accessible name lists the count of each status. */
  readonly progressBar: Locator;
  readonly executions: Locator;
  readonly addCasesButton: Locator;
  readonly addCasesDialog: Locator;
  readonly startLink: Locator;

  constructor(private readonly page: Page) {
    this.heading = page.getByRole("heading", { level: 1 });
    this.newCycleButton = page.getByRole("button", { name: "New cycle" });
    this.list = page.getByRole("table", { name: "Test cycles of the project" });
    this.summary = page.getByRole("region", { name: "Cycle summary" });
    this.progressBar = this.summary.getByRole("img", { name: /^Results: / });
    this.executions = page.getByRole("table", { name: /^Executions of / });
    this.addCasesButton = page.getByRole("button", { name: "Add cases" });
    this.addCasesDialog = page.getByRole("dialog", { name: "Add cases to the cycle" });
    this.startLink = page.getByRole("link", { name: /^(Start|Continue) executing$/ });
  }

  async gotoList(): Promise<void> {
    await this.page.goto("/tests/cycles");
  }

  async goto(cycleKey: string): Promise<void> {
    await this.page.goto(`/tests/cycles/${cycleKey}`);
  }

  async createCycle(fields: { name: string; environment?: string; build?: string }): Promise<void> {
    await this.newCycleButton.click();
    const dialog = this.page.getByRole("dialog", { name: "New test cycle" });
    await dialog.getByLabel("Name", { exact: true }).fill(fields.name);
    if (fields.environment) {
      await dialog.getByLabel("Environment").fill(fields.environment);
    }
    if (fields.build) {
      await dialog.getByLabel("Build or version").fill(fields.build);
    }
    await dialog.getByRole("button", { name: "Create cycle" }).click();
  }

  /** Adds every case of `folder`, subfolders included, through the "Add cases" dialog. */
  async addFolder(folder: string, expectedCount: number): Promise<void> {
    await this.addCasesButton.click();
    const folders = this.addCasesDialog.getByRole("navigation", { name: "Folders" });
    await folders.getByRole("button", { name: new RegExp(`^${folder}\\b`) }).click();
    await this.addCasesDialog.getByRole("button", { name: `Add all ${expectedCount} matching` }).click();
  }

  /** A message announced after an action, such as "Added 3 cases.". */
  notice(text: string): Locator {
    return this.page.getByRole("main").getByRole("status").filter({ hasText: text });
  }

  row(text: string): Locator {
    return this.executions.getByRole("row").filter({ hasText: text });
  }

  /** Data rows, without the header row. */
  get rows(): Locator {
    return this.executions.locator("tbody").getByRole("row");
  }
}
