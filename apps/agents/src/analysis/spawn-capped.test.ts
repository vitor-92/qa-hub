import { describe, expect, it } from "vitest";

import { SpawnError, spawnCapped } from "./spawn-capped.ts";

// Node itself stands in for the analyzer: a real executable, spawned without a shell.
const node = process.execPath;
const options = { cwd: process.cwd(), timeoutMs: 10_000, maxOutputBytes: 1024 };

async function failureOf(run: Promise<unknown>) {
  const error: unknown = await run.then(
    () => undefined,
    (reason: unknown) => reason,
  );
  expect(error).toBeInstanceOf(SpawnError);
  return (error as SpawnError).failure;
}

describe("spawnCapped", () => {
  it("returns stdout of a successful run", async () => {
    await expect(spawnCapped(node, ["-e", "process.stdout.write('{\"ok\":true}')"], options)).resolves.toBe('{"ok":true}');
  });

  it("passes arguments verbatim, without a shell", async () => {
    const tricky = 'a b "c" & echo injected; $(whoami)';
    const out = await spawnCapped(node, ["-e", "process.stdout.write(process.argv[1])", tricky], options);
    expect(out).toBe(tricky);
  });

  it("kills a child that runs past the timeout", async () => {
    const started = performance.now();
    const failure = await failureOf(spawnCapped(node, ["-e", "setTimeout(() => {}, 30000)"], { ...options, timeoutMs: 200 }));
    expect(failure.reason).toBe("timeout");
    expect(performance.now() - started).toBeLessThan(5_000);
  });

  it("kills a child whose output exceeds the cap", async () => {
    const failure = await failureOf(
      spawnCapped(node, ["-e", "process.stdout.write('x'.repeat(100000)); setTimeout(() => {}, 30000)"], options),
    );
    expect(failure.reason).toBe("output_too_large");
  });

  it("reports a non-zero exit with the end of stderr", async () => {
    const failure = await failureOf(
      spawnCapped(node, ["-e", "console.error('qa-analyze: root not found'); process.exit(1)"], options),
    );
    expect(failure).toMatchObject({ reason: "exit_code", exitCode: 1, stderr: "qa-analyze: root not found" });
  });

  it("reports a missing binary as not found", async () => {
    const failure = await failureOf(spawnCapped("qa-hub-no-such-binary-7f3a", [], options));
    expect(failure.reason).toBe("not_found");
  });

  it("stops when the caller aborts", async () => {
    const controller = new AbortController();
    const run = spawnCapped(node, ["-e", "setTimeout(() => {}, 30000)"], { ...options, signal: controller.signal });
    setTimeout(() => {
      controller.abort();
    }, 50);
    expect((await failureOf(run)).reason).toBe("aborted");
  });
});
