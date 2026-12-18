import type { Locator, Page } from "@playwright/test";

/** Docs: the document list and the Markdown editor. */
export class DocsPage {
  readonly newButton: Locator;
  readonly dialog: Locator;
  readonly title: Locator;
  readonly body: Locator;
  readonly preview: Locator;
  readonly saveButton: Locator;
  readonly publishButton: Locator;
  readonly syncStatus: Locator;
  readonly overwriteButton: Locator;

  constructor(private readonly page: Page) {
    this.newButton = page.getByRole("button", { name: "New document" });
    this.dialog = page.getByRole("dialog");
    this.title = page.getByLabel("Title");
    this.body = page.getByLabel("Markdown", { exact: true });
    this.preview = page.getByTestId("document-preview");
    this.saveButton = page.getByRole("button", { name: "Save", exact: true });
    this.publishButton = page.getByRole("button", { name: /^Publish (to Confluence|changes|again)$/ });
    this.syncStatus = page.getByTestId("sync-status");
    this.overwriteButton = page.getByRole("button", { name: "Overwrite the Confluence page" });
  }

  async goto(): Promise<void> {
    await this.page.goto("/docs");
  }

  /** Creates a blank document from the list and waits for its editor. */
  async create(title: string, kind: string): Promise<void> {
    await this.newButton.click();
    await this.dialog.getByLabel("Title").fill(title);
    await this.dialog.getByLabel("Kind").selectOption({ label: kind });
    await this.dialog.getByRole("button", { name: "Create" }).click();
    await this.page.waitForURL(/\/docs\/[0-9a-f-]{36}$/);
  }

  notice(text: string): Locator {
    return this.page.getByRole("main").getByRole("status").filter({ hasText: text });
  }
}
