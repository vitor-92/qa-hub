#!/usr/bin/env node
/**
 * Runs the API, the web app and the agents service together, with each
 * line prefixed by the service it came from. Ctrl+C stops all three.
 *
 *   pnpm dev:all            # real providers (Claude Code, Codex, Ollama)
 *   pnpm dev:all --replay   # recorded runs: no model, no clone, no cost
 *
 * Reads `.env` at the repository root, as the API does. Variables already
 * set in the shell win over the file.
 */
import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "..");
const envFile = path.join(root, ".env");
if (existsSync(envFile)) {
  process.loadEnvFile(envFile);
}

const replay = process.argv.includes("--replay");
const env = { ...process.env };
if (replay) {
  env.QA_HUB_REPLAY = "true";
  env.QA_HUB_REPLAY_SKIP_CLONE = "true";
}
if (!env.AGENTS_TOKEN || env.AGENTS_TOKEN.length < 16) {
  console.error("Set AGENTS_TOKEN (16+ characters) in .env: the API and the agents service share it.");
  process.exit(1);
}

const webPort = env.WEB_PORT ?? "3100";
const services = [
  { name: "api", color: 36, command: "cargo", args: ["run", "-q", "-p", "qa-hub-api"] },
  { name: "web", color: 35, command: "pnpm", args: ["--filter", "@qa-hub/web", "exec", "next", "dev", "-p", webPort] },
  { name: "agents", color: 33, command: "pnpm", args: ["--filter", "@qa-hub/agents", "dev"] },
];

const children = services.map((service) => {
  // On Windows, pnpm and cargo are resolved through the shell; the arguments
  // above are fixed, so passing one command line is safe.
  const child =
    process.platform === "win32"
      ? spawn([service.command, ...service.args].join(" "), { cwd: root, env, shell: true, stdio: ["ignore", "pipe", "pipe"] })
      : spawn(service.command, service.args, { cwd: root, env, stdio: ["ignore", "pipe", "pipe"] });
  const prefix = `\x1b[${service.color}m${service.name.padEnd(6)}\x1b[0m | `;
  for (const stream of [child.stdout, child.stderr]) {
    let pending = "";
    stream.on("data", (chunk) => {
      const lines = (pending + chunk.toString()).split(/\r?\n/);
      pending = lines.pop() ?? "";
      for (const line of lines) {
        process.stdout.write(prefix + line + "\n");
      }
    });
  }
  child.on("exit", (code) => {
    process.stdout.write(`${prefix}exited with code ${code ?? "null"}\n`);
    stopAll();
  });
  return child;
});

let stopping = false;
function stopAll() {
  if (stopping) {
    return;
  }
  stopping = true;
  for (const child of children) {
    if (child.exitCode === null && child.pid !== undefined) {
      // On Windows the shell's children survive a plain kill.
      if (process.platform === "win32") {
        spawn("taskkill", ["/pid", String(child.pid), "/T", "/F"], { stdio: "ignore" });
      } else {
        child.kill("SIGTERM");
      }
    }
  }
}

process.on("SIGINT", stopAll);
process.on("SIGTERM", stopAll);
console.log(
  `Starting the API, web (http://127.0.0.1:${webPort}) and agents${replay ? " in replay mode (no model is called)" : ""}…`,
);
