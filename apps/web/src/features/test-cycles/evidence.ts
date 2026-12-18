/** Largest file the API accepts by default (`EVIDENCE_MAX_BYTES`). */
export const EVIDENCE_MAX_BYTES = 20 * 1024 * 1024;

/** What the file picker offers; the API decides from the content, not from this list. */
export const EVIDENCE_ACCEPT =
  "image/png,image/jpeg,image/webp,image/gif,application/pdf,text/plain,.log,.txt,application/json,video/mp4,video/webm,application/zip";

interface ClipboardItemLike {
  kind: string;
  type: string;
  getAsFile: () => File | null;
}

/** The images in a paste, such as a screenshot copied with Print Screen. */
export function pastedImages(items: ArrayLike<ClipboardItemLike> | null | undefined): File[] {
  if (!items) {
    return [];
  }
  return Array.from(items)
    .filter((item) => item.kind === "file" && item.type.startsWith("image/"))
    .flatMap((item) => {
      const file = item.getAsFile();
      return file ? [file] : [];
    });
}

/** A name for a pasted image, which arrives without one: `screenshot-2026-12-18-14-05-09.png`. */
export function pastedName(at: Date, type: string): string {
  const extension = type.split("/")[1]?.replace("jpeg", "jpg").replace(/[^a-z0-9]/g, "") || "png";
  const pad = (n: number) => String(n).padStart(2, "0");
  const stamp = [
    at.getFullYear(),
    pad(at.getMonth() + 1),
    pad(at.getDate()),
    pad(at.getHours()),
    pad(at.getMinutes()),
    pad(at.getSeconds()),
  ].join("-");
  return `screenshot-${stamp}.${extension}`;
}

/** `1536` → `1.5 KB`. Binary units, written the way people read them. */
export function formatBytes(bytes: number): string {
  if (bytes < 1024) {
    return `${bytes} B`;
  }
  const units = ["KB", "MB", "GB"];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value >= 10 ? Math.round(value) : Math.round(value * 10) / 10} ${units[unit]}`;
}
