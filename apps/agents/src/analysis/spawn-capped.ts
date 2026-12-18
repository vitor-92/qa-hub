import { spawn } from "node:child_process";

export interface SpawnCappedOptions {
  cwd: string;
  timeoutMs: number;
  /** Largest stdout accepted, in bytes. The child is killed past it. */
  maxOutputBytes: number;
  signal?: AbortSignal;
}

export type SpawnFailure =
  | { reason: "not_found"; message: string }
  | { reason: "timeout"; message: string }
  | { reason: "output_too_large"; message: string }
  | { reason: "exit_code"; message: string; exitCode: number | null; stderr: string }
  | { reason: "aborted"; message: string };

export class SpawnError extends Error {
  constructor(readonly failure: SpawnFailure) {
    super(failure.message);
    this.name = "SpawnError";
  }
}

const STDERR_TAIL = 2_000;

/**
 * Runs a program with an argument array and no shell, so nothing in the
 * arguments (a workspace path, a file name) is ever interpreted by one. The
 * run is bounded in time and in output size: a stuck or chatty child is
 * killed instead of holding the task or filling memory.
 */
export function spawnCapped(command: string, args: readonly string[], options: SpawnCappedOptions): Promise<string> {
  return new Promise((resolve, reject) => {
    let settled = false;
    const chunks: Buffer[] = [];
    let size = 0;
    let stderr = "";

    const child = spawn(command, args, {
      cwd: options.cwd,
      shell: false,
      windowsHide: true,
      stdio: ["ignore", "pipe", "pipe"],
    });

    const fail = (failure: SpawnFailure) => {
      if (settled) return;
      settled = true;
      cleanup();
      child.kill();
      reject(new SpawnError(failure));
    };

    const timer = setTimeout(() => {
      fail({ reason: "timeout", message: `${command} did not finish within ${options.timeoutMs} ms` });
    }, options.timeoutMs);
    const onAbort = () => {
      fail({ reason: "aborted", message: `${command} was cancelled` });
    };
    options.signal?.addEventListener("abort", onAbort, { once: true });
    const cleanup = () => {
      clearTimeout(timer);
      options.signal?.removeEventListener("abort", onAbort);
    };
    if (options.signal?.aborted === true) {
      onAbort();
      return;
    }

    child.stdout.on("data", (chunk: Buffer) => {
      size += chunk.length;
      if (size > options.maxOutputBytes) {
        fail({ reason: "output_too_large", message: `${command} printed more than ${options.maxOutputBytes} bytes` });
        return;
      }
      chunks.push(chunk);
    });
    child.stderr.on("data", (chunk: Buffer) => {
      stderr = (stderr + chunk.toString()).slice(-STDERR_TAIL);
    });
    child.on("error", (error: NodeJS.ErrnoException) => {
      fail(
        error.code === "ENOENT"
          ? { reason: "not_found", message: `${command} not found` }
          : { reason: "exit_code", message: `could not start ${command}: ${error.message}`, exitCode: null, stderr },
      );
    });
    child.on("close", (code) => {
      if (settled) return;
      if (code === 0) {
        settled = true;
        cleanup();
        resolve(Buffer.concat(chunks).toString("utf8"));
      } else {
        fail({ reason: "exit_code", message: `${command} exited with ${code}`, exitCode: code, stderr: stderr.trim() });
      }
    });
  });
}
