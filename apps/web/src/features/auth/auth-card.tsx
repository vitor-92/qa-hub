import type { ReactNode } from "react";
import type { Route } from "next";
import Link from "next/link";

interface AuthCardProps {
  title: string;
  subtitle: string;
  /** The link to the other auth page, e.g. "New to QA Hub? Create an account". */
  switchPrompt: string;
  switchAction: string;
  switchHref: Route;
  children: ReactNode;
}

/** The framed form shared by the sign-in and sign-up pages. */
export function AuthCard({ title, subtitle, switchPrompt, switchAction, switchHref, children }: AuthCardProps) {
  return (
    <div className="rounded-2xl border border-line bg-surface p-6 sm:p-8">
      <h1 className="text-xl font-semibold tracking-tight text-fg">{title}</h1>
      <p className="mt-1.5 text-sm text-fg-muted">{subtitle}</p>
      <div className="mt-6">{children}</div>
      <p className="mt-6 text-sm text-fg-muted">
        {switchPrompt}{" "}
        <Link href={switchHref} className="font-medium text-accent underline-offset-4 hover:underline">
          {switchAction}
        </Link>
      </p>
    </div>
  );
}
