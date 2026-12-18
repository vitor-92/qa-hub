import { expect, test } from "../../support/fixtures";
import { newAccount } from "../../support/users";

test.describe("Authentication", () => {
  test("a new visitor registers and lands on their dashboard", { tag: "@smoke" }, async ({ page, registerPage, shell }) => {
    const account = newAccount("Newcomer");

    await registerPage.goto();
    await registerPage.register(account);

    await expect(page).toHaveURL("/");
    await expect(shell.pageHeading).toHaveText("Dashboard");
    await expect(page.getByText(`An overview of quality in ${account.name}'s workspace.`)).toBeVisible();
    await expect(shell.workspaceSwitcher).toContainText(`${account.name}'s workspace`);
  });

  test("signing in with a wrong password shows an error and keeps the visitor on the sign-in page", async ({
    page,
    loginPage,
    createUser,
  }) => {
    const user = await createUser("Forgetful");

    await loginPage.goto();
    await loginPage.signIn(user.email, "not-the-right-password");

    await expect(loginPage.error).toHaveText("The email or password is incorrect.");
    await expect(page).toHaveURL("/login");
  });

  test("a signed-out visitor is sent to sign in and returned to the page they asked for", { tag: "@smoke" }, async ({
    page,
    loginPage,
    shell,
    createUser,
  }) => {
    const user = await createUser("Returning");

    await page.goto("/settings/projects");

    await expect(page).toHaveURL("/login?next=%2Fsettings%2Fprojects");
    await expect(loginPage.heading).toBeVisible();

    await loginPage.signIn(user.email, user.password);

    await expect(page).toHaveURL("/settings/projects");
    await expect(shell.pageHeading).toHaveText("Settings");
  });

  test("every app page requires a session", async ({ page }) => {
    for (const path of ["/", "/tests/cases", "/settings/members"]) {
      await test.step(path, async () => {
        await page.goto(path);
        await expect(page).toHaveURL(/\/login(\?|$)/);
      });
    }
  });

  test("signing out ends the session", async ({ page, loginPage, shell, createUser }) => {
    const user = await createUser("Leaving");
    await loginPage.goto();
    await loginPage.signIn(user.email, user.password);
    await expect(shell.pageHeading).toHaveText("Dashboard");

    await shell.signOutButton.click();

    await expect(page).toHaveURL("/login");
    await page.goto("/");
    await expect(page).toHaveURL("/login");
  });
});
