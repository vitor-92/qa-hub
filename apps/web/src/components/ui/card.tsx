import type { ReactNode } from "react";

import { cn } from "@/lib/cn";

interface CardProps {
  title?: string;
  description?: string;
  className?: string;
  children: ReactNode;
}

/** A titled surface that groups related content on a page. */
export function Card({ title, description, className, children }: CardProps) {
  return (
    <section className={cn("rounded-xl border border-line bg-surface p-5 sm:p-6", className)}>
      {title ? (
        <header className="mb-4">
          <h2 className="text-base font-semibold text-fg">{title}</h2>
          {description ? <p className="mt-1 text-sm text-fg-muted">{description}</p> : null}
        </header>
      ) : null}
      {children}
    </section>
  );
}
