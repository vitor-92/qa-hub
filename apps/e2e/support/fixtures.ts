import { test as base } from "@playwright/test";

import { QaHubApi, type Project, type Workspace } from "./api";
import { BASE_URL } from "./env";
import { AiStudioPage } from "./pages/ai-studio-page";
import { AppShell } from "./pages/app-shell";
import { CaseLibraryPage } from "./pages/case-library-page";
import { CasePage } from "./pages/case-page";
import { CyclePage } from "./pages/cycle-page";
import { DocsPage } from "./pages/docs-page";
import { ExecutionPlayer } from "./pages/execution-player";
import { IntegrationsPage } from "./pages/integrations-page";
import { LoginPage } from "./pages/login-page";
import { MembersPage } from "./pages/members-page";
import { ProjectsPage } from "./pages/projects-page";
import { RegisterPage } from "./pages/register-page";
import { RepoQualityPage } from "./pages/repo-quality-page";
import { readRunData, type RunData } from "./run-data";
import { uniqueId, type TestUser } from "./users";

interface Fixtures {
  /** Accounts and the shared workspace created by the setup project. */
  run: RunData;
  /** API helpers acting as the signed-in user of this page (shares its cookies). */
  api: QaHubApi;
  /**
   * A workspace created for this test alone and made active in the browser,
   * so tests that change members or projects never see each other's data.
   */
  workspace: Workspace;
  /** A project in `workspace`, the only one, so the Tests pages show it. Key `CHK`. */
  project: Project;
  /** Registers a separate account, without signing this page in as it. */
  createUser: (label: string) => Promise<TestUser>;
  shell: AppShell;
  loginPage: LoginPage;
  registerPage: RegisterPage;
  membersPage: MembersPage;
  projectsPage: ProjectsPage;
  libraryPage: CaseLibraryPage;
  casePage: CasePage;
  cyclePage: CyclePage;
  player: ExecutionPlayer;
  aiStudioPage: AiStudioPage;
  repoQualityPage: RepoQualityPage;
  integrationsPage: IntegrationsPage;
  docsPage: DocsPage;
}

export const test = base.extend<Fixtures>({
  run: async ({}, use) => {
    await use(readRunData());
  },

  api: async ({ page }, use) => {
    await use(new QaHubApi(page.request));
  },

  workspace: async ({ api, context }, use, testInfo) => {
    const workspace = await api.createWorkspace(`E2E ${testInfo.title.slice(0, 40)} ${uniqueId()}`);
    await context.addCookies([{ name: "qa_workspace", value: workspace.id, url: BASE_URL, httpOnly: true }]);
    await use(workspace);
  },

  project: async ({ api, workspace }, use) => {
    await use(await api.createProject(workspace.id, "CHK", "Checkout"));
  },

  createUser: async ({ playwright }, use) => {
    const contexts: Awaited<ReturnType<typeof playwright.request.newContext>>[] = [];
    await use(async (label) => {
      // A separate request context, so registering does not replace the
      // session of the page under test.
      const request = await playwright.request.newContext({ baseURL: BASE_URL });
      contexts.push(request);
      return new QaHubApi(request).register(label);
    });
    await Promise.all(contexts.map((request) => request.dispose()));
  },

  shell: async ({ page }, use) => {
    await use(new AppShell(page));
  },
  loginPage: async ({ page }, use) => {
    await use(new LoginPage(page));
  },
  registerPage: async ({ page }, use) => {
    await use(new RegisterPage(page));
  },
  membersPage: async ({ page }, use) => {
    await use(new MembersPage(page));
  },
  projectsPage: async ({ page }, use) => {
    await use(new ProjectsPage(page));
  },
  libraryPage: async ({ page }, use) => {
    await use(new CaseLibraryPage(page));
  },
  casePage: async ({ page }, use) => {
    await use(new CasePage(page));
  },
  cyclePage: async ({ page }, use) => {
    await use(new CyclePage(page));
  },
  player: async ({ page }, use) => {
    await use(new ExecutionPlayer(page));
  },
  aiStudioPage: async ({ page }, use) => {
    await use(new AiStudioPage(page));
  },
  repoQualityPage: async ({ page }, use) => {
    await use(new RepoQualityPage(page));
  },
  integrationsPage: async ({ page }, use) => {
    await use(new IntegrationsPage(page));
  },
  docsPage: async ({ page }, use) => {
    await use(new DocsPage(page));
  },
});

export { expect } from "@playwright/test";
