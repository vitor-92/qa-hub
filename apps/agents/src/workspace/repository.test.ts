import { describe, expect, it } from "vitest";

import { RepositorySource } from "./repository.ts";

const github = (url: string, ref?: string) =>
  RepositorySource.safeParse({ kind: "github", url, ...(ref === undefined ? {} : { ref }) }).success;

describe("RepositorySource", () => {
  it("accepts public GitHub repository URLs", () => {
    expect(github("https://github.com/vitor-92/qa-hub")).toBe(true);
    expect(github("https://github.com/vitor-92/qa-hub.git")).toBe(true);
    expect(github("https://github.com/org/repo/", "release/1.2")).toBe(true);
  });

  it("rejects other hosts, schemes and deeper paths", () => {
    expect(github("http://github.com/org/repo")).toBe(false);
    expect(github("https://gitlab.com/org/repo")).toBe(false);
    expect(github("https://github.com.evil.io/org/repo")).toBe(false);
    expect(github("file:///etc")).toBe(false);
    expect(github("https://github.com/org/repo/tree/main")).toBe(false);
  });

  it("rejects refs that could be read as git options or escape the repo", () => {
    expect(github("https://github.com/org/repo", "--upload-pack=touch /tmp/x")).toBe(false);
    expect(github("https://github.com/org/repo", "-x")).toBe(false);
    expect(github("https://github.com/org/repo", "../../etc")).toBe(false);
    expect(github("https://github.com/org/repo", "main; rm -rf /")).toBe(false);
  });
});
