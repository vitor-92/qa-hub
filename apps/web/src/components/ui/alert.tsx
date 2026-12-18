import type { ReactNode } from "react";

import { cn } from "@/lib/cn";

interface AlertProps {
  tone: "danger" | "success";
  children: ReactNode;
  className?: string;
}

/**
 * A message announced to assistive tech when it appears: errors as alerts,
 * confirmations as polite status updates.
 */
export function Alert({ tone, children, className }: AlertProps) {
  return (
    <p
      role={tone === "danger" ? "alert" : "status"}
      className={cn(
        "rounded-lg border px-3 py-2.5 text-sm text-fg",
        tone === "danger" ? "border-danger bg-danger-soft" : "border-success bg-surface-raised",
        className,
      )}
    >
      {children}
    </p>
  );
}
