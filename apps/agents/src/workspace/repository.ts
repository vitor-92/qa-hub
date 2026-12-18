import { execFile } from "node:child_process";
import { mkdtemp, rm, stat } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { promisify } from "node:util";

import { z } from "zod";

const execFileAsync = promisify(execFile);

const GITHUB_URL = /^https:\/\/github\.com\/[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+?(\.git)?\/?$/;
const GIT_REF = /^[A-Za-z0-9._/-]{1,200}$/;

/**
 * Where a repository task reads code from. Public GitHub repositories are
 * cloned; local paths exist for the CLI and evals and are refused by the HTTP
 * server unless explicitly enabled.
 */
export const RepositorySource = z.discriminatedUnion("kind", [
  z.object({
    kind: z.literal("github"),
    url: z.string().regex(GITHUB_URL, "must be https://github.com/<owner>/<repo>"),
    ref: z
      .string()
      .regex(GIT_REF, "must be a branch or tag name")
      .refine((ref) => !ref.startsWith("-") && !ref.includes(".."), "must be a branch or tag name")
      .optional(),
  }),
  z.object({
    kind: z.literal("local"),
    path: z.string().min(1),
  }),
]);
export type RepositorySource = z.infer<typeof RepositorySource>;

export interface Workspace {
  dir: string;
  /** Removes the clone. A no-op for local paths, which are never deleted. */
  dispose(): Promise<void>;
}

/** Makes a repository available on disk for a read-only agent run. */
export async function openWorkspace(source: RepositorySource, signal?: AbortSignal): Promise<Workspace> {
  if (source.kind === "local") {
    const dir = path.resolve(source.path);
    if (!(await stat(dir)).isDirectory()) {
      throw new Error(`${dir} is not a directory`);
    }
    return { dir, dispose: async () => {} };
  }

  const dir = await mkdtemp(path.join(tmpdir(), "qa-hub-repo-"));
  const args = ["clone", "--depth", "1", "--single-branch", "--no-tags"];
  if (source.ref !== undefined) {
    args.push("--branch", source.ref);
  }
  // `--` ends option parsing, so a crafted URL can never become a git flag.
  args.push("--", source.url, dir);

  try {
    await execFileAsync("git", args, {
      timeout: 120_000,
      ...(signal === undefined ? {} : { signal }),
      env: {
        ...process.env,
        GIT_TERMINAL_PROMPT: "0", // fail instead of asking for credentials
        GIT_LFS_SKIP_SMUDGE: "1", // never download large binaries
      },
    });
  } catch (error) {
    await rm(dir, { recursive: true, force: true });
    throw new Error(`could not clone ${source.url}`, { cause: error });
  }

  return { dir, dispose: () => rm(dir, { recursive: true, force: true }) };
}
