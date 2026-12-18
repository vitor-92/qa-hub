"use client";

import { FileText, Trash2 } from "lucide-react";
import { useTranslations } from "next-intl";

import { evidenceHref, type Evidence } from "@/lib/api";

import { formatBytes } from "./evidence";

interface EvidenceListProps {
  files: readonly Evidence[];
  onOpen: (evidence: Evidence) => void;
  /** Whether the person may delete this file; `null` hides delete buttons. */
  canDelete: ((evidence: Evidence) => boolean) | null;
  onDelete: (evidence: Evidence) => void;
}

/** Thumbnails for images, file chips for everything else. */
export function EvidenceList({ files, onOpen, canDelete, onDelete }: EvidenceListProps) {
  const t = useTranslations("testCycles.player.evidence");
  if (files.length === 0) {
    return null;
  }
  return (
    <ul className="flex flex-wrap gap-2" aria-label={t("listLabel")}>
      {files.map((file) => (
        <li key={file.id} className="group relative">
          {file.is_image ? (
            <button
              type="button"
              onClick={() => onOpen(file)}
              className="block overflow-hidden rounded-lg border border-line hover:border-accent"
              aria-label={t("view", { name: file.filename })}
            >
              {/* eslint-disable-next-line @next/next/no-img-element */}
              <img
                src={evidenceHref(file)}
                alt={file.filename}
                loading="lazy"
                className="h-20 w-28 bg-canvas object-cover"
              />
            </button>
          ) : (
            <a
              href={evidenceHref(file)}
              className="flex h-20 w-28 flex-col justify-between rounded-lg border border-line bg-surface-raised p-2 text-xs text-fg-muted hover:border-accent hover:text-fg"
            >
              <FileText aria-hidden className="size-4" />
              <span className="line-clamp-2 break-all">{file.filename}</span>
              <span className="text-fg-subtle">{formatBytes(file.size_bytes)}</span>
            </a>
          )}
          {canDelete?.(file) ? (
            <button
              type="button"
              onClick={() => onDelete(file)}
              aria-label={t("delete", { name: file.filename })}
              className="absolute right-1 top-1 rounded-md bg-canvas/90 p-1 text-fg-muted opacity-0 transition-opacity hover:text-danger focus-visible:opacity-100 group-hover:opacity-100"
            >
              <Trash2 aria-hidden className="size-3.5" />
            </button>
          ) : null}
        </li>
      ))}
    </ul>
  );
}
