import { spawn } from "node:child_process";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";

import { ProviderError, type AgentProvider, type ProviderRunRequest, type ProviderRunResult } from "./types.ts";

export interface CodexOptions {
  model?: string;
  binary?: string;
}

/**
 * Runs tasks through the OpenAI Codex CLI in non-interactive mode
 * (`codex exec`), so a ChatGPT subscription can power QA Hub the same way a
 * Claude subscription does. The CLI runs with a read-only sandbox in the
 * workspace, returns its final message as JSON matching `--output-schema`, and
 * gets the skill text inlined in the prompt.
 *
 * Status: experimental. Written against the documented `codex exec` flags but
 * not yet exercised end to end in this repository's CI.
 */
export class CodexProvider implements AgentProvider {
  readonly id = "codex";
  readonly label = "Codex (OpenAI Codex CLI)";
  readonly capabilities = { repositoryAccess: true, subagents: false, nativeSkills: false };

  private readonly binary: string;

  constructor(private readonly options: CodexOptions = {}) {
    this.binary = options.binary ?? "codex";
  }

  async detect() {
    try {
      const { stdout } = await this.exec(["--version"], { timeoutMs: 10_000 });
      return { available: true, detail: stdout.trim() };
    } catch {
      return { available: false, detail: "Codex CLI not found; install it and run `codex login`" };
    }
  }

  async run(request: ProviderRunRequest): Promise<ProviderRunResult> {
    const scratch = await mkdtemp(path.join(tmpdir(), "qa-hub-codex-"));
    const schemaFile = path.join(scratch, "schema.json");
    const answerFile = path.join(scratch, "answer.json");

    try {
      await writeFile(schemaFile, JSON.stringify(request.outputSchema));
      const args = [
        "exec",
        "--sandbox",
        "read-only",
        "--skip-git-repo-check",
        "--output-schema",
        schemaFile,
        "--output-last-message",
        answerFile,
        "--cd",
        request.workspaceDir ?? scratch,
      ];
      if (this.options.model !== undefined) {
        args.push("--model", this.options.model);
      }
      args.push("-"); // read the prompt from stdin

      request.onEvent({ type: "status", message: "Codex is working" });
      await this.exec(args, {
        stdin: `${request.systemPrompt}\n\n${request.prompt}`,
        timeoutMs: request.limits.timeoutMs,
        signal: request.signal,
      });

      const answer = await readFile(answerFile, "utf8");
      try {
        return { output: JSON.parse(answer), usage: { inputTokens: 0, outputTokens: 0 } };
      } catch (error) {
        throw new ProviderError("invalid_output", "Codex did not return JSON", { cause: error });
      }
    } finally {
      await rm(scratch, { recursive: true, force: true });
    }
  }

  private exec(
    args: string[],
    { stdin, timeoutMs, signal }: { stdin?: string; timeoutMs: number; signal?: AbortSignal },
  ): Promise<{ stdout: string }> {
    return new Promise((resolve, reject) => {
      // On Windows the CLI is a .cmd shim that only starts through a shell,
      // and a shell splits unquoted arguments on spaces.
      const useShell = process.platform === "win32";
      const child = spawn(this.binary, useShell ? args.map(quoteForShell) : args, {
        shell: useShell,
        timeout: timeoutMs,
        stdio: ["pipe", "pipe", "pipe"],
        ...(signal === undefined ? {} : { signal }),
      });
      let stdout = "";
      let stderr = "";
      child.stdout.on("data", (chunk: Buffer) => (stdout += chunk.toString()));
      child.stderr.on("data", (chunk: Buffer) => (stderr += chunk.toString()));
      child.on("error", (error) => {
        reject(new ProviderError("unavailable", "could not start the Codex CLI", { cause: error }));
      });
      child.on("close", (code) => {
        if (code === 0) {
          resolve({ stdout });
        } else {
          reject(new ProviderError("execution_failed", `codex exited with ${code}: ${stderr.slice(-500)}`));
        }
      });
      child.stdin.end(stdin ?? "");
    });
  }
}

function quoteForShell(arg: string): string {
  return /[\s"]/.test(arg) ? `"${arg.replaceAll('"', '\\"')}"` : arg;
}
