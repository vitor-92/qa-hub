import type { Locator, Page } from "@playwright/test";

/** Test Data: generators on one tab, the validator on the other. */
export class TestDataPage {
  readonly generators: Locator;
  readonly countInput: Locator;
  readonly seedInput: Locator;
  readonly generateButton: Locator;
  readonly results: Locator;
  readonly resultItems: Locator;
  readonly records: Locator;
  readonly status: Locator;
  readonly validateTab: Locator;
  readonly valueInput: Locator;
  readonly validateButton: Locator;

  constructor(private readonly page: Page) {
    this.generators = page.getByRole("navigation", { name: "Generators" });
    this.countInput = page.getByLabel("How many");
    this.seedInput = page.getByLabel("Seed", { exact: true });
    this.generateButton = page.getByRole("button", { name: "Generate", exact: true });
    this.results = page.getByRole("region", { name: /^Results/ });
    this.resultItems = this.results.getByRole("listitem");
    this.records = this.results.getByRole("article");
    // The page's live region: copy, generate and download confirmations.
    this.status = page.getByRole("main").getByRole("status");
    this.validateTab = page.getByRole("tab", { name: "Validate" });
    this.valueInput = page.getByLabel("Value", { exact: true });
    this.validateButton = page.getByRole("button", { name: "Validate", exact: true });
  }

  async goto(): Promise<void> {
    await this.page.goto("/test-data");
  }

  async pick(generator: string): Promise<void> {
    await this.generators.getByRole("button", { name: generator, exact: true }).click();
  }

  /** Fills count and seed, then presses Enter in the seed field, which generates. */
  async generate({ count, seed }: { count: number; seed?: number }): Promise<void> {
    await this.countInput.fill(String(count));
    await this.seedInput.fill(seed === undefined ? "" : String(seed));
    await this.seedInput.press("Enter");
  }

  /** The values of a document batch, in order. */
  async values(): Promise<string[]> {
    const names = await this.resultItems.getByRole("button", { name: /^Copy / }).evaluateAll((buttons) =>
      buttons.map((button) => button.getAttribute("aria-label") ?? ""),
    );
    return names.map((name) => name.replace(/^Copy /, ""));
  }

  async validate(value: string): Promise<void> {
    await this.valueInput.fill(value);
    await this.validateButton.click();
  }
}
