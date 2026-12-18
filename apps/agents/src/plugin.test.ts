import { readFile, readdir } from "node:fs/promises";
import path from "node:path";

import { describe, expect, it } from "vitest";

import { PLUGIN_DIR, loadSkillText } from "./skills.ts";
import { TASKS } from "./tasks/index.ts";

/**
 * The plugin is code too: a task that names a skill or subagent that does not
 * exist would fail only at run time, on a paid model call. These checks move
 * that failure to CI.
 */

function frontmatter(markdown: string): Record<string, string> {
  const block = /^---\r?\n([\s\S]*?)\r?\n---/.exec(markdown)?.[1] ?? "";
  return Object.fromEntries(
    block
      .split(/\r?\n/)
      .map((line) => /^(\w[\w-]*):\s*(.*)$/.exec(line))
      .filter((match): match is RegExpExecArray => match !== null)
      .map((match) => [match[1] ?? "", match[2] ?? ""]),
  );
}

describe("qa-hub plugin", () => {
  it("has a manifest named after the plugin", async () => {
    const manifest = JSON.parse(await readFile(path.join(PLUGIN_DIR, ".claude-plugin", "plugin.json"), "utf8")) as {
      name: string;
    };
    expect(manifest.name).toBe("qa-hub");
  });

  it("gives every skill a name matching its folder and a when-to-use description", async () => {
    const skills = await readdir(path.join(PLUGIN_DIR, "skills"));
    expect(skills.length).toBeGreaterThan(0);
    for (const skill of skills) {
      const meta = frontmatter(await readFile(path.join(PLUGIN_DIR, "skills", skill, "SKILL.md"), "utf8"));
      expect(meta.name, skill).toBe(skill);
      expect(meta.description, skill).toMatch(/Use when/);
    }
  });

  it("gives every subagent a name matching its file and read-only tools", async () => {
    const agents = await readdir(path.join(PLUGIN_DIR, "agents"));
    for (const file of agents) {
      const meta = frontmatter(await readFile(path.join(PLUGIN_DIR, "agents", file), "utf8"));
      expect(meta.name, file).toBe(file.replace(/\.md$/, ""));
      expect(meta.tools, file).toBe("Read, Grep, Glob");
    }
  });

  it.each([...TASKS.values()].map((task) => [task.id, task] as const))(
    "%s only references skills and subagents that exist",
    async (_id, task) => {
      const skills = await readdir(path.join(PLUGIN_DIR, "skills"));
      const agents = (await readdir(path.join(PLUGIN_DIR, "agents"))).map((file) => file.replace(/\.md$/, ""));
      for (const skill of task.skills) expect(skills).toContain(skill);
      for (const agent of task.subagents) expect(agents).toContain(agent);
    },
  );

  it("inlines a skill without its frontmatter but with its references", async () => {
    const text = await loadSkillText("test-reliability-review");
    expect(text).not.toMatch(/^---/m);
    expect(text).toContain('<reference file="references/smells.md">');
  });
});
