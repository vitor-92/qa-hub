import type { Locator, Page } from "@playwright/test";

/** Settings > Projects. */
export class ProjectsPage {
  readonly createButton: Locator;
  readonly keyInput: Locator;
  readonly nameInput: Locator;
  readonly descriptionInput: Locator;
  readonly activeTable: Locator;
  readonly archivedTable: Locator;
  readonly error: Locator;
  readonly status: Locator;
  readonly readOnlyNotice: Locator;

  constructor(private readonly page: Page) {
    this.createButton = page.getByRole("button", { name: "Create project" });
    this.keyInput = page.getByLabel("Key", { exact: true });
    this.nameInput = page.getByLabel("Name", { exact: true });
    this.descriptionInput = page.getByLabel("Description", { exact: true });
    this.activeTable = page.getByRole("table", { name: /^Active projects/ });
    this.archivedTable = page.getByRole("table", { name: /^Archived projects/ });
    this.error = page.getByRole("main").getByRole("alert");
    this.status = page.getByRole("main").getByRole("status");
    this.readOnlyNotice = page.getByText("Only owners, admins and leads can create, edit or archive projects.");
  }

  async goto(): Promise<void> {
    await this.page.goto("/settings/projects");
  }

  async create(project: { key: string; name: string; description?: string }): Promise<void> {
    await this.keyInput.fill(project.key);
    await this.nameInput.fill(project.name);
    if (project.description !== undefined) {
      await this.descriptionInput.fill(project.description);
    }
    await this.createButton.click();
  }

  row(table: Locator, name: string): Locator {
    return table.getByRole("row").filter({ has: this.page.getByRole("rowheader", { name, exact: true }) });
  }

  async rename(currentName: string, key: string, newName: string): Promise<void> {
    await this.page.getByRole("button", { name: `Edit ${currentName}` }).click();
    const dialog = this.page.getByRole("dialog", { name: `Edit project ${key}` });
    await dialog.getByLabel("Name", { exact: true }).fill(newName);
    await dialog.getByRole("button", { name: "Save changes" }).click();
  }

  async archive(name: string): Promise<void> {
    await this.page.getByRole("button", { name: `Archive ${name}` }).click();
  }

  async restore(name: string): Promise<void> {
    await this.page.getByRole("button", { name: `Restore ${name}` }).click();
  }
}
