"use client";

import { useEffect, useId, useRef, type ReactNode } from "react";

import { cn } from "@/lib/cn";

interface DialogProps {
  open: boolean;
  /** Called when the dialog closes itself: Escape, a backdrop click or a form with method="dialog". */
  onClose: () => void;
  title: string;
  description?: string;
  /** `wide` for dialogs that hold a table. */
  size?: "default" | "wide";
  children: ReactNode;
}

/**
 * A modal built on the native `<dialog>`, which provides the focus trap, the
 * Escape key, returning focus to the trigger and making the page behind it
 * inert. `open` drives `showModal()` and `close()`.
 */
export function Dialog({ open, onClose, title, description, size = "default", children }: DialogProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const descriptionId = useId();

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) {
      return;
    }
    if (open && !dialog.open) {
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  return (
    <dialog
      ref={dialogRef}
      aria-labelledby={titleId}
      aria-describedby={description ? descriptionId : undefined}
      onClose={onClose}
      // A click that lands on the dialog element itself is a click on the backdrop.
      onClick={(event) => {
        if (event.target === event.currentTarget) {
          onClose();
        }
      }}
      className={cn(
        "m-auto max-h-[calc(100dvh-2rem)] overflow-y-auto rounded-xl border border-line bg-surface p-0 text-fg",
        size === "wide" ? "w-[min(48rem,calc(100vw-2rem))]" : "w-[min(30rem,calc(100vw-2rem))]",
      )}
    >
      <div className="p-5 sm:p-6">
        <h2 id={titleId} className="text-base font-semibold text-fg">
          {title}
        </h2>
        {description ? (
          <p id={descriptionId} className="mt-1.5 text-sm text-fg-muted">
            {description}
          </p>
        ) : null}
        <div className="mt-5">{children}</div>
      </div>
    </dialog>
  );
}
