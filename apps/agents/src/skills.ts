import { readFile, readdir } from "node:fs/promises";
import path from "node:path";

/**
 * The QA Hub plugin (`plugins/qa-hub`) is the single home of the team's QA
 * know-how: skills and subagents in Claude Code's plugin format. Claude loads
 * it natively. For providers that cannot, the same skill text is inlined in
 * the prompt, so every provider works from identical instructions.
 */
export const PLUGIN_DIR = path.resolve(import.meta.dirname, "../../../plugins/qa-hub");
export const PLUGIN_NAME = "qa-hub";

/** Fully qualified name Claude Code uses for a plugin skill or subagent. */
export function qualified(name: string): string {
  return `${PLUGIN_NAME}:${name}`;
}

const FRONTMATTER = /^---\r?\n[\s\S]*?\r?\n---\r?\n/;

export function stripFrontmatter(markdown: string): string {
  return markdown.replace(FRONTMATTER, "").trim();
}

/** Skill body plus its reference files, ready to paste into a prompt. */
export async function loadSkillText(name: string, pluginDir = PLUGIN_DIR): Promise<string> {
  const skillDir = path.join(pluginDir, "skills", name);
  const body = stripFrontmatter(await readFile(path.join(skillDir, "SKILL.md"), "utf8"));

  const referencesDir = path.join(skillDir, "references");
  const references = await readdir(referencesDir).catch(() => [] as string[]);
  const referenceTexts = await Promise.all(
    references
      .filter((file) => file.endsWith(".md"))
      .sort()
      .map(async (file) => {
        const text = await readFile(path.join(referencesDir, file), "utf8");
        return `<reference file="references/${file}">\n${text.trim()}\n</reference>`;
      }),
  );

  return [`<skill name="${name}">`, body, ...referenceTexts, "</skill>"].join("\n\n");
}

export async function loadSkills(names: readonly string[], pluginDir = PLUGIN_DIR): Promise<string> {
  const texts = await Promise.all(names.map((name) => loadSkillText(name, pluginDir)));
  return texts.join("\n\n");
}
