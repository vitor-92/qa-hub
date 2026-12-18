import { describe, expect, it } from "vitest";

import { formatBytes, pastedImages, pastedName } from "./evidence";

const file = (name: string) => ({ name }) as unknown as File;

describe("pastedImages", () => {
  it("keeps image files and drops text and other files", () => {
    const items = [
      { kind: "string", type: "text/plain", getAsFile: () => null },
      { kind: "file", type: "image/png", getAsFile: () => file("a.png") },
      { kind: "file", type: "application/pdf", getAsFile: () => file("b.pdf") },
      { kind: "file", type: "image/jpeg", getAsFile: () => null },
    ];
    expect(pastedImages(items).map((f) => f.name)).toEqual(["a.png"]);
  });

  it("copes with no clipboard data", () => {
    expect(pastedImages(null)).toEqual([]);
  });
});

describe("pastedName", () => {
  it("stamps the time and picks the extension from the type", () => {
    const at = new Date(2026, 11, 18, 14, 5, 9);
    expect(pastedName(at, "image/png")).toBe("screenshot-2026-12-18-14-05-09.png");
    expect(pastedName(at, "image/jpeg")).toBe("screenshot-2026-12-18-14-05-09.jpg");
    expect(pastedName(at, "image/")).toBe("screenshot-2026-12-18-14-05-09.png");
  });
});

describe("formatBytes", () => {
  it("uses the largest unit that keeps the number readable", () => {
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(20 * 1024 * 1024)).toBe("20 MB");
  });
});
