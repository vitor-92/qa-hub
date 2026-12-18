import Link from "next/link";

import { cn } from "@/lib/cn";

interface LogoProps {
  /** Accessible name of the link, the app name. */
  label: string;
  size?: "md" | "lg";
}

/** The QA Hub mark. Links home. */
export function Logo({ label, size = "md" }: LogoProps) {
  return (
    <Link
      href="/"
      aria-label={label}
      className={cn(
        "grid shrink-0 place-items-center rounded-xl bg-accent font-mono font-bold tracking-tight text-on-accent",
        size === "lg" ? "size-12 text-base" : "size-10 text-sm",
      )}
    >
      <span aria-hidden>QA</span>
    </Link>
  );
}
