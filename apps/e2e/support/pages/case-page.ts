import type { Locator, Page } from "@playwright/test";

/** A test case's page, and the form that creates one. */
export class CasePage {
  readonly heading: Locator;
  readonly saveButton: Locator;
  readonly createButton: Locator;
  readonly addStepButton: Locator;

  constructor(private readonly page: Page) {
    this.heading = page.getByRole("heading", { level: 1 });
    this.saveButton = page.getByRole("button", { name: "Save changes" });
    this.createButton = page.getByRole("button", { name: "Create case" });
    this.addStepButton = page.getByRole("button", { name: "Add step" });
  }

  async goto(key: string): Promise<void> {
    await this.page.goto(`/tests/cases/${key}`);
  }

  tab(name: "Details" | "Steps" | "Links" | "History"): Locator {
    return this.page.getByRole("tab", { name: new RegExp(`^${name}`) });
  }

  panel(name: "Details" | "Steps" | "Links" | "History"): Locator {
    return this.page.getByRole("tabpanel", { name: new RegExp(`^${name}`) });
  }

  /** A field of the details form, on the case page or the create page. */
  field(label: string): Locator {
    return this.page.getByLabel(label, { exact: true });
  }

  step(number: number): Locator {
    return this.page.getByRole("listitem", { name: `Step ${number}`, exact: true });
  }

  async fillStep(number: number, step: { action: string; expected?: string }): Promise<void> {
    await this.step(number).getByLabel("Action").fill(step.action);
    if (step.expected !== undefined) {
      await this.step(number).getByLabel("Expected result").fill(step.expected);
    }
  }

  notice(text: string): Locator {
    return this.page.getByRole("main").getByRole("status").filter({ hasText: text });
  }
}
