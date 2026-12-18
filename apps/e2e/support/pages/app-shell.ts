import type { Locator, Page } from "@playwright/test";

/** The signed-in frame: navigation rail, workspace switcher and sign-out. */
export class AppShell {
  readonly nav: Locator;
  readonly pageHeading: Locator;
  readonly signOutButton: Locator;
  readonly workspaceSwitcher: Locator;
  readonly switcherDialog: Locator;

  constructor(private readonly page: Page) {
    this.nav = page.getByRole("navigation", { name: "Main navigation" });
    this.pageHeading = page.getByRole("heading", { level: 1 });
    this.signOutButton = page.getByRole("button", { name: "Sign out" });
    this.workspaceSwitcher = page.getByRole("button", { name: /^Current workspace:/ });
    this.switcherDialog = page.getByRole("dialog", { name: "Switch workspace" });
  }

  navLink(name: string): Locator {
    return this.nav.getByRole("link", { name, exact: true });
  }

  async openWorkspaceSwitcher(): Promise<Locator> {
    await this.workspaceSwitcher.click();
    return this.switcherDialog;
  }

  async switchTo(workspaceName: string): Promise<void> {
    const dialog = await this.openWorkspaceSwitcher();
    await dialog.getByRole("button", { name: new RegExp(`^${escapeRegExp(workspaceName)}`) }).click();
  }

  async createWorkspace(name: string): Promise<void> {
    const dialog = await this.openWorkspaceSwitcher();
    await dialog.getByLabel("Workspace name", { exact: true }).fill(name);
    await dialog.getByRole("button", { name: "Create workspace" }).click();
  }
}

function escapeRegExp(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}
