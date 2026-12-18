"use client";

import { navItemsIn, type NavSection } from "@/config/navigation";

import { NavLink } from "./nav-link";

interface NavSectionListProps {
  section: NavSection;
  variant: "rail" | "list";
  onNavigate?: () => void;
}

/** One group of navigation links, rendered from the navigation config. */
export function NavSectionList({ section, variant, onNavigate }: NavSectionListProps) {
  return (
    <ul className="flex flex-col gap-1">
      {navItemsIn(section).map((item) => (
        <li key={item.id}>
          <NavLink item={item} variant={variant} onNavigate={onNavigate} />
        </li>
      ))}
    </ul>
  );
}
