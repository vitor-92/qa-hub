"use client";

import { useState, type FormEvent } from "react";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { SelectField } from "@/components/ui/select-field";
import { TextField } from "@/components/ui/text-field";
import { TextareaField } from "@/components/ui/textarea-field";
import type { CycleStatus, TestCycle, TestCyclesApi } from "@/lib/api";

import { ActionFeedback, type Feedback } from "../settings/action-feedback";

import { failure } from "./feedback";
import { CYCLE_STATUSES } from "./status";

interface CycleFormDialogProps {
  open: boolean;
  onClose: () => void;
  api: TestCyclesApi;
  members: readonly { id: string; name: string }[];
  /** The cycle to edit; a new cycle when absent. */
  cycle?: TestCycle;
  onSaved: (cycle: TestCycle) => void;
}

/** Creates a cycle, or edits the plan of an existing one. */
export function CycleFormDialog({ open, onClose, api, members, cycle, onSaved }: CycleFormDialogProps) {
  const t = useTranslations("testCycles.form");
  const tStatus = useTranslations("testCycles.enums.cycleStatus");
  const [feedback, setFeedback] = useState<Feedback>(null);
  const [saving, setSaving] = useState(false);

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const data = new FormData(event.currentTarget);
    const text = (name: string) => String(data.get(name) ?? "").trim();
    const date = (name: string) => text(name) || null;
    const owner = text("owner_id") || null;
    setSaving(true);
    setFeedback(null);
    try {
      const saved = cycle
        ? await api.updateCycle(cycle.id, {
            name: text("name"),
            description: text("description"),
            environment: text("environment"),
            build: text("build"),
            status: text("status") as CycleStatus,
            planned_start: date("planned_start"),
            planned_end: date("planned_end"),
            owner_id: owner,
          })
        : await api.createCycle({
            name: text("name"),
            description: text("description"),
            environment: text("environment"),
            build: text("build"),
            planned_start: date("planned_start"),
            planned_end: date("planned_end"),
            owner_id: owner,
          });
      onSaved(saved);
    } catch (error) {
      setFeedback(failure(error));
    } finally {
      setSaving(false);
    }
  }

  return (
    <Dialog open={open} onClose={onClose} title={cycle ? t("editTitle") : t("createTitle")} description={t("description")}>
      {/* Remount on open so the fields start from the cycle each time. */}
      {open ? (
        <form onSubmit={submit} className="flex flex-col gap-4">
          <ActionFeedback feedback={feedback} />
          <TextField
            label={t("name")}
            name="name"
            required
            maxLength={200}
            defaultValue={cycle?.name ?? ""}
            placeholder={t("namePlaceholder")}
            autoFocus
          />
          <TextareaField label={t("descriptionLabel")} name="description" defaultValue={cycle?.description ?? ""} />
          <div className="grid gap-4 sm:grid-cols-2">
            <TextField
              label={t("environment")}
              name="environment"
              maxLength={100}
              defaultValue={cycle?.environment ?? ""}
              placeholder={t("environmentPlaceholder")}
            />
            <TextField
              label={t("build")}
              name="build"
              maxLength={100}
              defaultValue={cycle?.build ?? ""}
              placeholder={t("buildPlaceholder")}
            />
            <TextField label={t("plannedStart")} name="planned_start" type="date" defaultValue={cycle?.planned_start ?? ""} />
            <TextField label={t("plannedEnd")} name="planned_end" type="date" defaultValue={cycle?.planned_end ?? ""} />
          </div>
          <div className="grid gap-4 sm:grid-cols-2">
            <SelectField
              label={t("owner")}
              name="owner_id"
              defaultValue={cycle ? (cycle.owner?.id ?? "") : ""}
              options={[
                { value: "", label: cycle ? t("noOwner") : t("ownerMe") },
                ...members.map((member) => ({ value: member.id, label: member.name })),
              ]}
            />
            {cycle ? (
              <SelectField
                label={t("status")}
                name="status"
                defaultValue={cycle.status}
                options={CYCLE_STATUSES.map((status) => ({ value: status, label: tStatus(status) }))}
              />
            ) : null}
          </div>
          <div className="flex justify-end gap-3">
            <Button variant="secondary" onClick={onClose}>
              {t("cancel")}
            </Button>
            <Button type="submit" disabled={saving}>
              {cycle ? t("save") : t("create")}
            </Button>
          </div>
        </form>
      ) : null}
    </Dialog>
  );
}
