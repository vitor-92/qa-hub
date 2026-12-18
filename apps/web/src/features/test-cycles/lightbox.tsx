"use client";

import { useTranslations } from "next-intl";

import { Dialog } from "@/components/ui/dialog";
import { evidenceHref, type Evidence } from "@/lib/api";

/** An evidence image at full size. */
export function Lightbox({ evidence, onClose }: { evidence: Evidence | null; onClose: () => void }) {
  const t = useTranslations("testCycles.player.evidence");
  return (
    <Dialog open={evidence !== null} onClose={onClose} title={evidence?.filename ?? ""} size="wide">
      {evidence ? (
        <div className="flex flex-col gap-3">
          {/* Served by the API with its own CSP; next/image cannot proxy an authorized download. */}
          {/* eslint-disable-next-line @next/next/no-img-element */}
          <img
            src={evidenceHref(evidence)}
            alt={evidence.filename}
            className="max-h-[70dvh] w-full rounded-lg border border-line bg-canvas object-contain"
          />
          <div className="flex justify-between gap-3 text-sm">
            <a href={evidenceHref(evidence)} target="_blank" rel="noreferrer" className="text-accent hover:underline">
              {t("openOriginal")}
            </a>
            <form method="dialog">
              <button type="submit" className="text-fg-muted hover:text-fg">
                {t("close")}
              </button>
            </form>
          </div>
        </div>
      ) : null}
    </Dialog>
  );
}
