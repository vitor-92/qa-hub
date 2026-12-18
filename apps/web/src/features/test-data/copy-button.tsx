"use client";

import { useEffect, useRef, useState, type ReactNode } from "react";
import { Check, Copy } from "lucide-react";
import { useTranslations } from "next-intl";

import { cn } from "@/lib/cn";

import { useAnnounce, writeClipboard } from "./announcer";

interface CopyButtonProps {
  /** What goes on the clipboard. */
  text: string;
  /** Accessible name, e.g. "Copy 529.982.247-25". */
  label: string;
  /** Read out after a successful copy. */
  announcement: string;
  /** Visible content; defaults to an icon with "Copy". */
  children?: ReactNode;
  iconOnly?: boolean;
  className?: string;
}

const FEEDBACK_MS = 1500;

/** Copies text with one click, confirms on the button and in the page's live region. */
export function CopyButton({ text, label, announcement, children, iconOnly = false, className }: CopyButtonProps) {
  const t = useTranslations("testData");
  const announce = useAnnounce();
  const [copied, setCopied] = useState(false);
  const timer = useRef<number | undefined>(undefined);

  useEffect(() => () => window.clearTimeout(timer.current), []);

  async function copy() {
    const ok = await writeClipboard(text);
    announce(ok ? announcement : t("announce.copyFailed"));
    if (ok) {
      setCopied(true);
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(() => setCopied(false), FEEDBACK_MS);
    }
  }

  const Icon = copied ? Check : Copy;
  return (
    <button
      type="button"
      onClick={copy}
      aria-label={label}
      title={label}
      className={cn(
        "inline-flex shrink-0 items-center gap-1.5 rounded-md px-2 py-1 text-xs font-medium transition-colors",
        copied ? "text-success" : "text-fg-muted hover:bg-surface-raised hover:text-fg",
        className,
      )}
    >
      {children ?? (
        <>
          <Icon aria-hidden className="size-3.5" />
          {iconOnly ? null : <span>{copied ? t("results.copied") : t("results.copy")}</span>}
        </>
      )}
    </button>
  );
}
