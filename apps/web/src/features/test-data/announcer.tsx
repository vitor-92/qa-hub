"use client";

import { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from "react";

/** `visual: false` keeps a message for screen readers only, for changes already visible on screen. */
type Announce = (message: string, options?: { visual?: boolean }) => void;

const AnnouncerContext = createContext<Announce>(() => {});

/** How long a message stays on screen. */
const VISIBLE_MS = 4000;

/**
 * A polite live region shared by the page: copy, generate and download
 * confirmations are read out by screen readers, and copies and downloads,
 * which change nothing on screen, also show as a toast. The region is always
 * mounted, so assistive tech is already watching it when the first message
 * arrives.
 */
export function AnnouncerProvider({ children }: { children: ReactNode }) {
  const [message, setMessage] = useState("");
  const [visual, setVisual] = useState(true);
  const timers = useRef<number[]>([]);

  useEffect(() => {
    const pending = timers.current;
    return () => pending.forEach((timer) => window.clearTimeout(timer));
  }, []);

  const announce = useCallback<Announce>((next, options) => {
    setVisual(options?.visual ?? true);
    timers.current.forEach((timer) => window.clearTimeout(timer));
    // Clearing first makes a repeated message ("Copied …" twice) count as a
    // change, so it is announced again.
    setMessage("");
    timers.current = [
      window.setTimeout(() => setMessage(next), 30),
      window.setTimeout(() => setMessage(""), VISIBLE_MS),
    ];
  }, []);

  return (
    <AnnouncerContext.Provider value={announce}>
      {children}
      <div className="pointer-events-none fixed inset-x-0 bottom-6 z-40 flex justify-center px-4">
        <p
          role="status"
          aria-live="polite"
          className={
            message && visual
              ? "rounded-full border border-line-strong bg-surface-raised px-4 py-2 text-sm font-medium text-fg shadow-lg"
              : "sr-only"
          }
        >
          {message}
        </p>
      </div>
    </AnnouncerContext.Provider>
  );
}

export function useAnnounce(): Announce {
  return useContext(AnnouncerContext);
}

/** Writes text to the clipboard. Resolves to `false` when the browser refuses. */
export async function writeClipboard(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}
