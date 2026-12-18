"use client";

import { useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react";

import { cn } from "@/lib/cn";

export interface MenuItem {
  id: string;
  label: string;
  onSelect: () => void;
  tone?: "default" | "danger";
  disabled?: boolean;
}

interface MenuProps {
  /** Accessible name of the trigger, such as "Actions for Payment". */
  label: string;
  /** What the trigger shows, usually an icon. */
  trigger: ReactNode;
  items: readonly MenuItem[];
  align?: "start" | "end";
  triggerClassName?: string;
}

/**
 * A menu button following the WAI-ARIA menu pattern: Enter, Space or the
 * arrow keys open it, arrows move between items, Escape and Tab close it and
 * focus returns to the trigger.
 */
export function Menu({ label, trigger, items, align = "end", triggerClassName }: MenuProps) {
  const [open, setOpen] = useState(false);
  const menuId = useId();
  const rootRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const itemRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const enabled = items.map((item, index) => (item.disabled ? -1 : index)).filter((index) => index >= 0);

  useEffect(() => {
    if (!open) {
      return;
    }
    const close = (event: PointerEvent) => {
      if (!rootRef.current?.contains(event.target as Node)) {
        setOpen(false);
      }
    };
    document.addEventListener("pointerdown", close);
    return () => document.removeEventListener("pointerdown", close);
  }, [open]);

  function focusItem(index: number | undefined) {
    if (index !== undefined) {
      itemRefs.current[index]?.focus();
    }
  }

  function openAt(position: "first" | "last") {
    setOpen(true);
    // Wait for the items to render before focusing one.
    requestAnimationFrame(() => focusItem(position === "first" ? enabled[0] : enabled.at(-1)));
  }

  function close(returnFocus: boolean) {
    setOpen(false);
    if (returnFocus) {
      triggerRef.current?.focus();
    }
  }

  function handleTriggerKeyDown(event: KeyboardEvent<HTMLButtonElement>) {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      openAt("first");
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      openAt("last");
    }
  }

  function handleMenuKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    const current = itemRefs.current.findIndex((node) => node === document.activeElement);
    const position = enabled.indexOf(current);
    if (event.key === "ArrowDown") {
      event.preventDefault();
      focusItem(enabled[(position + 1) % enabled.length]);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      focusItem(enabled[(position - 1 + enabled.length) % enabled.length]);
    } else if (event.key === "Home") {
      event.preventDefault();
      focusItem(enabled[0]);
    } else if (event.key === "End") {
      event.preventDefault();
      focusItem(enabled.at(-1));
    } else if (event.key === "Escape") {
      event.preventDefault();
      close(true);
    } else if (event.key === "Tab") {
      close(false);
    }
  }

  return (
    <div ref={rootRef} className="relative">
      <button
        ref={triggerRef}
        type="button"
        aria-label={label}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        onClick={() => (open ? close(false) : openAt("first"))}
        onKeyDown={handleTriggerKeyDown}
        className={cn(
          "grid size-7 place-items-center rounded-md text-fg-subtle transition-colors hover:bg-surface-raised hover:text-fg",
          triggerClassName,
        )}
      >
        {trigger}
      </button>
      {open ? (
        <div
          id={menuId}
          role="menu"
          aria-label={label}
          onKeyDown={handleMenuKeyDown}
          className={cn(
            "absolute top-full z-20 mt-1 min-w-44 rounded-lg border border-line-strong bg-surface-raised p-1 shadow-lg",
            align === "end" ? "right-0" : "left-0",
          )}
        >
          {items.map((item, index) => (
            <button
              key={item.id}
              ref={(node) => {
                itemRefs.current[index] = node;
              }}
              type="button"
              role="menuitem"
              tabIndex={-1}
              disabled={item.disabled}
              onClick={() => {
                close(true);
                item.onSelect();
              }}
              className={cn(
                "flex w-full rounded-md px-3 py-2 text-left text-sm transition-colors hover:bg-surface focus:bg-surface disabled:opacity-50",
                item.tone === "danger" ? "text-danger" : "text-fg",
              )}
            >
              {item.label}
            </button>
          ))}
        </div>
      ) : null}
    </div>
  );
}
