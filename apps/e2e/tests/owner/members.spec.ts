import { expect, test } from "../../support/fixtures";

test.describe("Members", () => {
  test.beforeEach(async ({ workspace, membersPage }) => {
    test.info().annotations.push({ type: "workspace", description: workspace.name });
    await membersPage.goto();
  });

  test("an owner adds a member, changes their role and removes them", { tag: "@smoke" }, async ({
    membersPage,
    createUser,
  }) => {
    const teammate = await createUser("Teammate");

    await test.step("add as tester", async () => {
      await membersPage.addMember(teammate.email, "tester");

      await expect(membersPage.status).toHaveText(`${teammate.email} was added as Tester.`);
      await expect(membersPage.row(teammate.name)).toContainText(teammate.email);
      await expect(membersPage.roleSelect(teammate.name)).toHaveValue("tester");
    });

    await test.step("promote to lead", async () => {
      await membersPage.changeRole(teammate.name, "lead");

      await expect(membersPage.status).toHaveText(`${teammate.name} is now Lead.`);
      await expect(membersPage.roleSelect(teammate.name)).toHaveValue("lead");
    });

    await test.step("remove", async () => {
      await membersPage.remove(teammate.name);

      await expect(membersPage.status).toHaveText(`${teammate.name} was removed from the workspace.`);
      await expect(membersPage.row(teammate.name)).toHaveCount(0);
    });
  });

  test("adding an email without an account explains what to do", async ({ membersPage }) => {
    await membersPage.addMember("nobody-here@example.com", "viewer");

    await expect(membersPage.error).toHaveText("No QA Hub account uses this email. Ask them to sign up first.");
  });

  test("the last owner cannot demote themselves", async ({ run: { owner }, membersPage }) => {
    await membersPage.changeRole(owner.name, "admin");

    await expect(membersPage.error).toHaveText(
      "A workspace must keep at least one owner. Make someone else an owner first.",
    );
    await expect(membersPage.roleSelect(owner.name)).toHaveValue("owner");
  });
});
