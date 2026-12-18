import { useId, type SelectHTMLAttributes } from "react";

import { cn } from "@/lib/cn";

interface SelectFieldProps extends Omit<SelectHTMLAttributes<HTMLSelectElement>, "id"> {
  label: string;
  /** Keeps the label for assistive tech only. */
  labelHidden?: boolean;
  /** Shorter control, for toolbars. */
  compact?: boolean;
  name?: string;
  options: readonly { value: string; label: string }[];
}

/** A labelled native select. */
export function SelectField({
  label,
  labelHidden = false,
  compact = false,
  options,
  className,
  ...selectProps
}: SelectFieldProps) {
  const id = useId();

  return (
    <div className="flex flex-col gap-1.5">
      <label htmlFor={id} className={labelHidden ? "sr-only" : "text-sm font-medium text-fg"}>
        {label}
      </label>
      <select
        id={id}
        className={cn(
          "w-full rounded-lg border border-line-strong bg-canvas px-3 text-sm text-fg transition-colors hover:border-fg-subtle disabled:opacity-60",
          compact ? "py-2" : "py-2.5",
          className,
        )}
        {...selectProps}
      >
        {options.map((option) => (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        ))}
      </select>
    </div>
  );
}
