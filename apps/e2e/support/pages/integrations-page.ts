import type { Locator, Page } from "@playwright/test";

/** The Integrations page: the Atlassian card and the per-project settings. */
export class IntegrationsPage {
  readonly heading: Locator;
  readonly atlassian: Locator;
  readonly siteUrl: Locator;
  readonly email: Locator;
  readonly apiToken: Locator;
  readonly connectButton: Locator;
  readonly testButton: Locator;
  readonly disconnectButton: Locator;
  readonly tokenHint: Locator;
  readonly projects: Locator;
  readonly dialog: Locator;

  constructor(private readonly page: Page) {
    this.heading = page.getByRole("heading", { level: 1, name: "Integrations" });
    this.atlassian = page
      .locator("section")
      .filter({ has: page.getByRole("heading", { name: "Atlassian: Jira and Confluence" }) });
    this.siteUrl = page.getByLabel("Site URL");
    this.email = page.getByLabel("Account email");
    this.apiToken = page.getByLabel("API token");
    this.connectButton = page.getByRole("button", { name: "Connect", exact: true });
    this.testButton = page.getByRole("button", { name: "Test connection" });
    this.disconnectButton = page.getByRole("button", { name: "Disconnect" });
    this.tokenHint = page.getByTestId("token-hint");
    this.projects = page.locator("section").filter({ has: page.getByRole("heading", { name: "Projects", exact: true }) });
    this.dialog = page.getByRole("dialog");
  }

  async goto(): Promise<void> {
    await this.page.goto("/integrations");
  }

  async connect(siteUrl: string, email: string, token: string): Promise<void> {
    await this.siteUrl.fill(siteUrl);
    await this.email.fill(email);
    await this.apiToken.fill(token);
    await this.connectButton.click();
  }

  projectRow(key: string): Locator {
    return this.projects.locator(`tr[data-project="${key}"]`);
  }

  configureButton(key: string): Locator {
    return this.page.getByRole("button", { name: `Configure ${key}` });
  }
}
