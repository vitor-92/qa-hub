import { expect, type Locator, type Page } from "@playwright/test";

function escape(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

/** Tests > Cases: the folder tree, the filters and the case table. */
export class CaseLibraryPage {
  readonly folders: Locator;
  readonly newFolderButton: Locator;
  readonly table: Locator;
  readonly search: Locator;
  readonly newCaseLink: Locator;
  readonly importExportButton: Locator;
  readonly bulkBar: Locator;

  constructor(private readonly page: Page) {
    this.folders = page.getByRole("navigation", { name: "Folders" });
    this.newFolderButton = this.folders.getByRole("button", { name: "New", exact: true });
    this.table = page.getByRole("table", { name: "Test cases" });
    this.search = page.getByRole("searchbox", { name: "Search cases" });
    this.newCaseLink = page.getByRole("link", { name: "New case" });
    this.importExportButton = page.getByRole("button", { name: "Import / export" });
    this.bulkBar = page.getByRole("region", { name: "Bulk actions" });
  }

  async goto(query = ""): Promise<void> {
    await this.page.goto(`/tests/cases${query}`);
  }

  /** A message announced after an action, such as "Folder Payments created.". */
  notice(text: string): Locator {
    return this.page.getByRole("main").getByRole("status").filter({ hasText: text });
  }

  /** The folder's link in the tree; its name ends with the case count, as in "Payments (3 cases)". */
  folder(name: string): Locator {
    return this.folders.getByRole("link", { name: new RegExp(`^${escape(name)} \\(\\d+ cases?\\)$`) });
  }

  async createFolder(name: string, parent?: string): Promise<void> {
    if (parent) {
      await this.folders.getByRole("button", { name: `Actions for folder ${parent}` }).click();
      await this.page.getByRole("menuitem", { name: "New subfolder" }).click();
    } else {
      await this.newFolderButton.click();
    }
    const dialog = this.page.getByRole("dialog");
    await dialog.getByLabel("Folder name").fill(name);
    await dialog.getByRole("button", { name: "Create folder" }).click();
  }

  row(text: string): Locator {
    return this.table.getByRole("row").filter({ hasText: text });
  }

  /** Data rows, without the header row. */
  get rows(): Locator {
    return this.table.locator("tbody").getByRole("row");
  }

  async searchFor(text: string): Promise<void> {
    await this.search.fill(text);
    await this.search.press("Enter");
  }

  /** Ticks `option` in a facet such as "Priority", then closes it. */
  async filter(facet: string, option: string): Promise<void> {
    const button = this.page.getByRole("button", { name: new RegExp(`^${escape(facet)}:`) });
    await button.click();
    await this.page.getByRole("checkbox", { name: option, exact: true }).check();
    await this.page.keyboard.press("Escape");
    await expect(button).toHaveAttribute("aria-expanded", "false");
  }

  async select(key: string): Promise<void> {
    await this.page.getByRole("checkbox", { name: `Select ${key}` }).check();
  }

  async bulkMoveTo(folder: string): Promise<void> {
    await this.bulkBar.getByRole("button", { name: "Edit selected" }).click();
    const dialog = this.page.getByRole("dialog");
    await dialog.getByLabel("Move to folder").selectOption({ label: folder });
    await dialog.getByRole("button", { name: "Apply" }).click();
  }
}
