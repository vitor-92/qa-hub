import { ATLASSIAN_EMAIL, ATLASSIAN_TOKEN } from "../../support/api";
import { ATLASSIAN_URL } from "../../support/env";
import { expect, test } from "../../support/fixtures";

test.describe("Viewer and integrations", () => {
  test("a viewer sees the integration status but cannot manage it", async ({ page, run, integrationsPage }) => {
    await integrationsPage.goto();

    await expect(integrationsPage.heading).toBeVisible();
    await expect(page.getByText("Ask an owner or admin of this workspace to connect Atlassian.")).toBeVisible();
    await expect(integrationsPage.siteUrl).toHaveCount(0);
    await expect(integrationsPage.connectButton).toHaveCount(0);
    await expect(page.getByRole("button", { name: /^Configure / })).toHaveCount(0);
    await expect(page.getByText("Coming soon")).toBeVisible();

    const connect = await page.request.post(`/api/v1/workspaces/${run.sharedWorkspace.id}/integrations/atlassian`, {
      data: { base_url: ATLASSIAN_URL, email: ATLASSIAN_EMAIL, api_token: ATLASSIAN_TOKEN },
    });
    expect(connect.status()).toBe(403);
  });
});
