import type { APIRequestContext } from "@playwright/test";

import { ATLASSIAN_EMAIL, ATLASSIAN_TOKEN } from "../../support/api";
import { ATLASSIAN_URL } from "../../support/env";
import { expect, test } from "../../support/fixtures";

/** What the mock Atlassian site received, newest last. */
async function received(
  request: APIRequestContext,
  path: string,
): Promise<{ method: string; path: string; body: unknown }[]> {
  const response = await request.get(`${ATLASSIAN_URL}/__mock/requests?path=${encodeURIComponent(path)}`);
  expect(response.ok()).toBe(true);
  return (await response.json()) as { method: string; path: string; body: unknown }[];
}

test.describe("Atlassian integration (mock site)", () => {
  test.beforeEach(({ workspace, project }) => {
    test.info().annotations.push({ type: "workspace", description: `${workspace.name} / ${project.key}` });
  });

  test("an owner connects Atlassian, tests it and configures a project", { tag: "@smoke" }, async ({
    page,
    integrationsPage,
  }) => {
    await integrationsPage.goto();
    await integrationsPage.connect(ATLASSIAN_URL, ATLASSIAN_EMAIL, ATLASSIAN_TOKEN);

    await expect(page.getByText(`Connected to ${ATLASSIAN_URL} as QA Bot.`)).toBeVisible();
    await expect(integrationsPage.atlassian.getByText("Connected", { exact: true })).toBeVisible();
    // Only the last four characters of the token ever come back.
    await expect(integrationsPage.tokenHint).toHaveText(`•••• ${ATLASSIAN_TOKEN.slice(-4)}`);
    await expect(page.getByText(ATLASSIAN_TOKEN)).toHaveCount(0);

    await integrationsPage.testButton.click();
    await expect(page.getByText("Atlassian answered: the connection works.")).toBeVisible();

    await integrationsPage.configureButton("CHK").click();
    const dialog = integrationsPage.dialog;
    await dialog.getByLabel("Jira project").selectOption({ label: "PAY – Payments" });
    await expect(dialog.getByLabel("Issue type for bugs")).toHaveValue("10004");
    await expect(dialog.getByLabel("Issue type for test cases")).toHaveValue("10010");
    await dialog.getByLabel("Confluence space").selectOption({ label: "QA – Quality Assurance" });
    await dialog.getByLabel("Parent page id").fill("777");
    await dialog.getByRole("button", { name: "Save" }).click();

    await expect(page.getByText("Settings saved for CHK.")).toBeVisible();
    const row = integrationsPage.projectRow("CHK");
    await expect(row).toContainText("PAY · Bug / Test");
    await expect(row).toContainText("QA · #777");
  });

  test("a failed execution becomes a Jira bug with its key linked back", async ({
    page,
    api,
    workspace,
    project,
    player,
  }) => {
    await api.connectAtlassian(workspace.id, ATLASSIAN_URL);
    await api.configureProject(workspace.id, project.id);
    const testCase = await api.createCase(workspace.id, project.id, {
      title: "Pay an order with Pix",
      steps: [
        { action: "Choose Pix at checkout", expected_result: "A QR code is shown" },
        { action: "Pay in the bank sandbox", expected_result: "The order is confirmed" },
      ],
    });
    const cycle = await api.createCycle(workspace.id, project.id, "Release 2.3 smoke");
    await api.addToCycle(workspace.id, project.id, cycle.key, [testCase.id]);
    const [execution] = await api.executions(workspace.id, project.id, cycle.key);
    if (!execution) {
      throw new Error("the cycle has no execution");
    }
    await api.recordResult(workspace.id, project.id, execution.id, "failed");

    await page.goto(`/tests/cycles/${cycle.key}/executions/${execution.id}`);
    await player.createJiraButton.click();
    const dialog = page.getByRole("dialog", { name: "Create Jira bug" });
    await dialog.getByLabel("Summary").fill("Pix payment is never confirmed");
    await dialog.getByLabel("Priority").selectOption("High");
    await dialog.getByLabel("Labels").fill("pix, release-2.3");
    await dialog.getByRole("button", { name: "Create bug" }).click();

    const created = page.getByRole("status").filter({ hasText: /Created PAY-\d+ in Jira\./ });
    await expect(created).toBeVisible();
    const key = (/PAY-\d+/.exec((await created.textContent()) ?? "") ?? [""])[0];
    await expect(created.getByRole("link", { name: key })).toHaveAttribute("href", `${ATLASSIAN_URL}/browse/${key}`);
    // The defect list shows the new issue with its live status.
    await expect(page.getByRole("link", { name: new RegExp(`^${key} To Do$`) })).toBeVisible();

    const issues = await received(page.request, "/rest/api/3/issue");
    const create = issues.filter((request) => request.method === "POST" && request.path === "/rest/api/3/issue").at(-1);
    const fields = (create?.body as { fields: Record<string, unknown> }).fields;
    expect(fields.summary).toBe("Pix payment is never confirmed");
    expect(fields.labels).toEqual(["qa-hub", "pix", "release-2.3"]);
    expect(issues.some((request) => request.path === `/rest/api/3/issue/${key}/remotelink`)).toBe(true);

    // Filing again for the same attempt asks first.
    await player.createJiraButton.click();
    await dialog.getByRole("button", { name: "Create bug" }).click();
    await expect(dialog.getByText("A Jira bug was already filed for this attempt")).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Create another anyway" })).toBeVisible();
  });

  test("an owner publishes a document to Confluence and resolves an edit made there", async ({
    page,
    api,
    workspace,
    project,
    docsPage,
  }) => {
    await api.connectAtlassian(workspace.id, ATLASSIAN_URL);
    await api.configureProject(workspace.id, project.id);

    await docsPage.goto();
    await docsPage.create("Release 2.3 test plan", "Test plan");
    await docsPage.body.fill("# Release 2.3 test plan\n\n## Scope\n\n- Pix payments\n- Coupons\n");
    await expect(docsPage.preview.getByRole("heading", { name: "Scope" })).toBeVisible();
    await docsPage.saveButton.click();
    await expect(docsPage.notice("Saved as version 2.")).toBeVisible();

    await expect(docsPage.syncStatus).toHaveCount(0);
    await docsPage.publishButton.click();
    // The version is the document's: version 2, saved above.
    await expect(docsPage.syncStatus).toContainText("Published v2");
    const pageLink = docsPage.syncStatus.getByRole("link", { name: "Open in Confluence" });
    const href = (await pageLink.getAttribute("href")) ?? "";
    const pageId = /pages\/(\d+)/.exec(href)?.[1];
    expect(pageId).toBeTruthy();

    // Someone edits the page in Confluence; QA Hub refuses to overwrite it silently.
    const edit = await page.request.post(`${ATLASSIAN_URL}/__mock/pages/${pageId ?? ""}/edit`);
    expect(edit.ok()).toBe(true);
    await docsPage.body.fill("# Release 2.3 test plan\n\n## Scope\n\n- Pix payments\n- Coupons\n- E-mail\n");
    await docsPage.saveButton.click();
    await expect(docsPage.notice("Saved as version 3.")).toBeVisible();
    await expect(docsPage.syncStatus).toContainText("Changed since v2 was published");
    await docsPage.publishButton.click();
    await expect(page.getByText("The page was edited in Confluence since QA Hub last published it.")).toBeVisible();
    await docsPage.overwriteButton.click();
    await expect(docsPage.syncStatus).toContainText("Published v3");
  });
});
