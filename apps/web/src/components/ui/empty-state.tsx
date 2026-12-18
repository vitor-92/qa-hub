import type { LucideIcon } from "lucide-react";

interface EmptyStateProps {
  icon: LucideIcon;
  title: string;
  body: string;
  /** Heading level of the title, so the state fits the page outline it sits in. */
  headingLevel?: "h2" | "h3";
}

export function EmptyState({ icon: Icon, title, body, headingLevel: Heading = "h2" }: EmptyStateProps) {
  return (
    <div className="flex flex-col items-start gap-4">
      <span className="grid size-11 place-items-center rounded-xl bg-accent-soft text-accent">
        <Icon aria-hidden className="size-5" />
      </span>
      <div>
        <Heading className="text-base font-semibold text-fg">{title}</Heading>
        <p className="mt-1.5 max-w-prose text-sm leading-relaxed text-fg-muted">{body}</p>
      </div>
    </div>
  );
}
