import { useId, type TextareaHTMLAttributes } from "react";

import { cn } from "@/lib/cn";

interface TextareaFieldProps extends Omit<
  TextareaHTMLAttributes<HTMLTextAreaElement>,
  "id" | "aria-invalid" | "aria-describedby"
> {
  label: string;
  /** Keeps the label for assistive tech only, for fields whose meaning is clear from a column heading. */
  labelHidden?: boolean;
  hint?: string;
  error?: string;
}

/** A labelled multi-line input, wired up like `TextField`. */
export function TextareaField({ label, labelHidden = false, hint, error, className, ...props }: TextareaFieldProps) {
  const id = useId();
  const hintId = `${id}-hint`;
  const errorId = `${id}-error`;
  const describedBy = [hint && !error ? hintId : null, error ? errorId : null].filter(Boolean).join(" ") || undefined;

  return (
    <div className="flex flex-col gap-1.5">
      <label htmlFor={id} className={labelHidden ? "sr-only" : "text-sm font-medium text-fg"}>
        {label}
      </label>
      <textarea
        id={id}
        rows={3}
        aria-invalid={error ? true : undefined}
        aria-describedby={describedBy}
        className={cn(
          "w-full resize-y rounded-lg border bg-canvas px-3 py-2 text-sm text-fg transition-colors placeholder:text-fg-subtle read-only:border-line read-only:bg-surface",
          error ? "border-danger" : "border-line-strong hover:border-fg-subtle",
          className,
        )}
        {...props}
      />
      {hint && !error ? (
        <p id={hintId} className="text-xs text-fg-subtle">
          {hint}
        </p>
      ) : null}
      {error ? (
        <p id={errorId} className="text-xs text-danger">
          {error}
        </p>
      ) : null}
    </div>
  );
}
