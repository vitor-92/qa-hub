"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { useTranslations } from "next-intl";

import { isNavItemActive, type NavItem } from "@/config/navigation";
import { cn } from "@/lib/cn";

interface NavLinkProps {
  item: NavItem;
  /** `rail`: icon above a short label. `list`: icon beside the full title. */
  variant: "rail" | "list";
  onNavigate?: () => void;
}

const variantClasses = {
  rail: "flex-col gap-1 px-1 py-2 text-center text-[0.6875rem] leading-tight",
  list: "gap-3 px-3 py-2.5 text-sm",
} as const;

export function NavLink({ item, variant, onNavigate }: NavLinkProps) {
  const pathname = usePathname();
  const t = useTranslations("nav.items");
  const active = isNavItemActive(item.href, pathname);
  const title = t(`${item.id}.title`);
  const Icon = item.icon;

  return (
    <Link
      href={item.href}
      onClick={onNavigate}
      aria-current={active ? "page" : undefined}
      // The rail shows a shortened label; the full title is the accessible name.
      aria-label={variant === "rail" ? title : undefined}
      title={variant === "rail" ? title : undefined}
      className={cn(
        "flex items-center rounded-lg font-medium transition-colors",
        variantClasses[variant],
        active ? "bg-accent-soft text-accent" : "text-fg-muted hover:bg-surface-raised hover:text-fg",
      )}
    >
      <Icon aria-hidden className="size-5 shrink-0" strokeWidth={active ? 2.2 : 1.8} />
      <span className="max-w-full truncate">{variant === "rail" ? t(`${item.id}.label`) : title}</span>
    </Link>
  );
}
