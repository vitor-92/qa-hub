import type { Locator, Page } from "@playwright/test";

/** One execution of a cycle: the steps, the evidence and the overall result. */
export class ExecutionPlayer {
  readonly heading: Locator;
  readonly steps: Locator;
  readonly fileInput: Locator;
  readonly evidence: Locator;
  readonly result: Locator;
  readonly suggestion: Locator;
  readonly saveButton: Locator;
  readonly readOnlyNotice: Locator;
  readonly createJiraButton: Locator;

  constructor(private readonly page: Page) {
    this.heading = page.getByRole("heading", { level: 1 });
    this.steps = page.getByRole("region", { name: "Steps" });
    this.fileInput = page.getByLabel("Upload evidence");
    this.evidence = page.getByRole("list", { name: "Attached files" });
    this.result = page.getByRole("radiogroup", { name: "Overall result" });
    this.suggestion = page.getByText(/^Steps suggest /);
    this.saveButton = page.getByRole("button", { name: "Save result", exact: true });
    this.readOnlyNotice = page.getByText("You can follow this execution but your role can't record results.");
    this.createJiraButton = page.getByRole("button", { name: "Create Jira bug" });
  }

  /** Step `position` (1-based); its accessible name carries its status, as in "Step 1, Passed". */
  step(position: number): Locator {
    return this.steps.getByRole("listitem", { name: new RegExp(`^Step ${position}, `) });
  }

  /** The status buttons of a step. */
  stepButton(position: number, status: "Passed" | "Failed" | "Blocked" | "Skipped"): Locator {
    return this.page.getByRole("group", { name: `Result of step ${position}` }).getByRole("button", { name: status });
  }

  thumbnail(filename: string): Locator {
    return this.evidence.getByRole("button", { name: `View ${filename}` });
  }

  /** A message announced after an action, such as "Result saved: Failed.". */
  notice(text: string): Locator {
    return this.page.getByRole("main").getByRole("status").filter({ hasText: text });
  }
}
