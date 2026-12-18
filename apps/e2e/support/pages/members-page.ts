import type { Locator, Page } from "@playwright/test";

import type { Role } from "../api";

const ROLE_LABELS: Record<Role, string> = {
  owner: "Owner",
  admin: "Admin",
  lead: "Lead",
  tester: "Tester",
  viewer: "Viewer",
};

/** Settings > Members. */
export class MembersPage {
  readonly table: Locator;
  readonly addEmail: Locator;
  readonly addRole: Locator;
  readonly addButton: Locator;
  readonly error: Locator;
  readonly status: Locator;
  readonly readOnlyNotice: Locator;

  constructor(private readonly page: Page) {
    this.table = page.getByRole("table", { name: /^Members of / });
    this.addEmail = page.getByLabel("Email", { exact: true });
    this.addRole = page.getByLabel("Role", { exact: true });
    this.addButton = page.getByRole("button", { name: "Add member" });
    this.error = page.getByRole("main").getByRole("alert");
    this.status = page.getByRole("main").getByRole("status");
    this.readOnlyNotice = page.getByText("Only owners and admins can add members or change roles.");
  }

  async goto(): Promise<void> {
    await this.page.goto("/settings/members");
  }

  row(name: string): Locator {
    return this.table.getByRole("row").filter({ has: this.page.getByRole("rowheader", { name }) });
  }

  roleSelect(name: string): Locator {
    return this.page.getByRole("combobox", { name: `Role of ${name}` });
  }

  async addMember(email: string, role: Role): Promise<void> {
    await this.addEmail.fill(email);
    await this.addRole.selectOption({ label: ROLE_LABELS[role] });
    await this.addButton.click();
  }

  async changeRole(name: string, role: Role): Promise<void> {
    await this.roleSelect(name).selectOption({ label: ROLE_LABELS[role] });
    await this.page.getByRole("button", { name: `Save role for ${name}` }).click();
  }

  async remove(name: string): Promise<void> {
    await this.page.getByRole("button", { name: `Remove ${name}` }).click();
    const dialog = this.page.getByRole("dialog", { name: `Remove ${name}?` });
    await dialog.getByRole("button", { name: "Remove member" }).click();
  }
}

export { ROLE_LABELS };
