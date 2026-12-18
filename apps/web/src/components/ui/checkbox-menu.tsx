"use client";

import { useEffect, useId, useRef, useState } from "react";
import { ChevronDown } from "lucide-react";

import { cn } from "@/lib/cn";

interface CheckboxMenuProps<T extends string> {
  /** Name of the facet, such as "Priority". */
  label: string;
  options: readonly { value: T; label: string }[];
  selected: readonly T[];
  onChange: (selected: T[]) => void;
  /** Shown in the button when nothing is selected, such as "Any". */
  anyLabel: string;
  clearLabel: string;
}

/**
 * A filter button that opens a group of checkboxes. The button shows what is
 * picked; Escape or a click outside closes the group.
 */
export function CheckboxMenu<T extends string>({
  label,
  options,
  selected,
  onChange,
  anyLabel,
  clearLabel,
}: CheckboxMenuProps<T>) {
  const [open, setOpen] = useState(false);
  const panelId = useId();
  const rootRef = useRef<HTMLDivElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);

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

  const chosen = options.filter((option) => selected.includes(option.value));
  const summary =
    chosen.length === 0
      ? anyLabel
      : chosen.length === 1
        ? chosen[0]!.label
        : `${chosen[0]!.label} +${chosen.length - 1}`;

  function toggle(value: T, checked: boolean) {
    const next = checked ? [...selected, value] : selected.filter((item) => item !== value);
    // Keep the options' order so URLs stay stable.
    onChange(options.map((option) => option.value).filter((item) => next.includes(item)));
  }

  return (
    <div
      ref={rootRef}
      className="relative"
      onKeyDown={(event) => {
        if (event.key === "Escape" && open) {
          event.preventDefault();
          setOpen(false);
          buttonRef.current?.focus();
        }
      }}
    >
      <button
        ref={buttonRef}
        type="button"
        aria-expanded={open}
        aria-controls={open ? panelId : undefined}
        onClick={() => setOpen(!open)}
        className={cn(
          "flex items-center gap-1.5 rounded-lg border px-3 py-2 text-sm transition-colors hover:border-fg-subtle",
          chosen.length > 0 ? "border-accent/60 bg-accent-soft text-fg" : "border-line-strong text-fg-muted",
        )}
      >
        <span className="text-fg-subtle">{label}:</span>
        <span className="max-w-40 truncate">{summary}</span>
        <ChevronDown aria-hidden className="size-3.5" />
      </button>
      {open ? (
        <div
          id={panelId}
          className="absolute left-0 top-full z-20 mt-1 min-w-52 rounded-lg border border-line-strong bg-surface-raised p-2 shadow-lg"
        >
          <fieldset>
            <legend className="sr-only">{label}</legend>
            {options.map((option) => (
              <label
                key={option.value}
                className="flex cursor-pointer items-center gap-2.5 rounded-md px-2 py-1.5 text-sm text-fg hover:bg-surface"
              >
                <input
                  type="checkbox"
                  className="size-4 accent-[var(--qa-accent)]"
                  checked={selected.includes(option.value)}
                  onChange={(event) => toggle(option.value, event.target.checked)}
                />
                {option.label}
              </label>
            ))}
          </fieldset>
          {chosen.length > 0 ? (
            <button
              type="button"
              onClick={() => onChange([])}
              className="mt-1 w-full rounded-md px-2 py-1.5 text-left text-xs text-fg-muted hover:bg-surface hover:text-fg"
            >
              {clearLabel}
            </button>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
