"use client";

import { useState, type FormEvent } from "react";
import { X } from "lucide-react";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { SelectField } from "@/components/ui/select-field";
import type { Link, LinkKind } from "@/lib/api";

import type { StatusIndex } from "../integrations/jira-status";

import { DefectLinks } from "./defect-links";

interface DefectsEditorProps {
  defects: readonly Link[];
  /** `null` when the person may only look. */
  onChange: ((defects: Link[]) => Promise<boolean>) | null;
  /** Live Jira statuses, when Jira is connected. */
  statuses?: StatusIndex;
}

/** Defects found by this execution: Jira keys or links to any tracker. */
export function DefectsEditor({ defects, onChange, statuses }: DefectsEditorProps) {
  const t = useTranslations("testCycles.player.defects");
  const [kind, setKind] = useState<LinkKind>("jira_issue");

  if (!onChange) {
    return <DefectLinks defects={defects} statuses={statuses} />;
  }

  async function add(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = event.currentTarget;
    const data = new FormData(form);
    const reference = String(data.get("ref") ?? "").trim();
    if (!reference || !onChange) {
      return;
    }
    const ok = await onChange([...defects, { kind, ref: reference, title: String(data.get("title") ?? "").trim() }]);
    if (ok) {
      form.reset();
    }
  }

  return (
    <div className="flex flex-col gap-3">
      {defects.length > 0 ? (
        <ul className="flex flex-col gap-1.5">
          {defects.map((defect, index) => (
            <li key={`${defect.kind}:${defect.ref}`} className="flex items-center justify-between gap-2 text-sm">
              <DefectLinks defects={[defect]} statuses={statuses} />
              <span className="min-w-0 flex-1 truncate text-xs text-fg-subtle">{defect.title}</span>
              <button
                type="button"
                aria-label={t("remove", { ref: defect.ref })}
                className="rounded p-1 text-fg-subtle hover:text-danger"
                onClick={() => void onChange(defects.filter((_, i) => i !== index))}
              >
                <X aria-hidden className="size-3.5" />
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <p className="text-sm text-fg-subtle">{t("none")}</p>
      )}
      <form onSubmit={add} className="flex flex-col gap-2">
        <div className="grid grid-cols-[7.5rem_minmax(0,1fr)] gap-2">
          <SelectField
            compact
            labelHidden
            label={t("kind")}
            value={kind}
            onChange={(event) => setKind(event.target.value as LinkKind)}
            options={[
              { value: "jira_issue", label: t("jira") },
              { value: "url", label: t("url") },
            ]}
          />
          <div>
            <label htmlFor="defect-ref" className="sr-only">
              {t("ref")}
            </label>
            <input
              id="defect-ref"
              name="ref"
              required
              placeholder={kind === "jira_issue" ? "PAY-123" : "https://"}
              className="w-full rounded-lg border border-line-strong bg-canvas px-3 py-2 text-sm text-fg placeholder:text-fg-subtle"
            />
          </div>
        </div>
        <label htmlFor="defect-title" className="sr-only">
          {t("title")}
        </label>
        <input
          id="defect-title"
          name="title"
          maxLength={200}
          placeholder={t("titlePlaceholder")}
          className="w-full rounded-lg border border-line-strong bg-canvas px-3 py-2 text-sm text-fg placeholder:text-fg-subtle"
        />
        <Button type="submit" size="sm" variant="secondary" className="self-start">
          {t("add")}
        </Button>
      </form>
    </div>
  );
}
