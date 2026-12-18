import type { Route } from "next";
import type { Messages } from "next-intl";
import {
  BookOpenText,
  ChartColumn,
  CirclePlay,
  Database,
  LayoutDashboard,
  ListChecks,
  Plug,
  ScanSearch,
  Settings,
  Sparkles,
  type LucideIcon,
} from "lucide-react";

/** Every nav item needs a label in the message catalogs, enforced by this type. */
export type NavItemId = keyof Messages["nav"]["items"];

/** `primary` and `secondary` are separated by a divider; `footer` sits at the bottom. */
export type NavSection = "primary" | "secondary" | "footer";

export interface NavItem {
  id: NavItemId;
  href: Route;
  icon: LucideIcon;
  section: NavSection;
}

/** The app's navigation, in display order. Adding a module is one line here. */
export const navItems: readonly NavItem[] = [
  { id: "dashboard", href: "/", icon: LayoutDashboard, section: "primary" },
  { id: "aiStudio", href: "/ai-studio", icon: Sparkles, section: "primary" },
  { id: "repoQuality", href: "/repo-quality", icon: ScanSearch, section: "primary" },
  { id: "testCases", href: "/tests/cases", icon: ListChecks, section: "primary" },
  { id: "testCycles", href: "/tests/cycles", icon: CirclePlay, section: "primary" },
  { id: "reports", href: "/tests/reports", icon: ChartColumn, section: "primary" },
  { id: "testData", href: "/test-data", icon: Database, section: "primary" },
  { id: "docs", href: "/docs", icon: BookOpenText, section: "primary" },
  { id: "integrations", href: "/integrations", icon: Plug, section: "secondary" },
  { id: "settings", href: "/settings", icon: Settings, section: "footer" },
];

export function navItemsIn(section: NavSection): NavItem[] {
  return navItems.filter((item) => item.section === section);
}

/**
 * Whether `pathname` is the item's page or one nested under it. The home page
 * only matches exactly, otherwise it would be active everywhere.
 */
export function isNavItemActive(href: string, pathname: string): boolean {
  if (href === "/") {
    return pathname === "/";
  }

  return pathname === href || pathname.startsWith(`${href}/`);
}
