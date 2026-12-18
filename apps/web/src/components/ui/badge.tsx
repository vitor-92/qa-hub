import type { ReactNode } from "react";

import { cn } from "@/lib/cn";

export type BadgeTone = "neutral" | "accent" | "success" | "warning" | "danger" | "muted";

/** Border, background and text classes of each tone, for elements that look like a badge but are links. */
export const BADGE_TONES: Record<BadgeTone, string> = {
  neutral: "border-line-strong text-fg",
  accent: "border-accent/50 bg-accent-soft text-accent",
  success: "border-success/50 bg-success/10 text-success",
  warning: "border-warning/50 bg-warning/10 text-warning",
  danger: "border-danger/50 bg-danger-soft text-danger",
  muted: "border-line text-fg-subtle",
};

interface BadgeProps {
  tone?: BadgeTone;
  children: ReactNode;
  className?: string;
  title?: string;
}

/** A short label such as a status or priority. Color is never the only signal: the text says it too. */
export function Badge({ tone = "neutral", children, className, title }: BadgeProps) {
  return (
    <span
      title={title}
      className={cn(
        "inline-flex items-center whitespace-nowrap rounded-full border px-2 py-0.5 text-xs font-medium",
        BADGE_TONES[tone],
        className,
      )}
    >
      {children}
    </span>
  );
}
