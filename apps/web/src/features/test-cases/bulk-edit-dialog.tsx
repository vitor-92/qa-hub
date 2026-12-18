"use client";

import { useState, useTransition, type FormEvent } from "react";
import { useTranslations } from "next-intl";

import { Alert } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { SelectField } from "@/components/ui/select-field";
import type { Priority, Status, TestFolder, TestLibraryApi } from "@/lib/api";

import { describeActionError, type ActionErrorDescription } from "../settings/action-error";
import { ActionFeedback } from "../settings/action-feedback";

import { buildFolderTree, flattenFolderTree } from "./folder-tree";
import { PRIORITIES, STATUSES } from "./options";

/** Option value for "leave this field alone". */
const KEEP = "";
/** Folder option value for "take the cases out of any folder". */
const ROOT = "root";

interface BulkEditDialogProps {
  open: boolean;
  onClose: () => void;
  api: TestLibraryApi;
  folders: readonly TestFolder[];
  caseIds: readonly string[];
  onDone: (updated: number) => void;
}

/** Moves the selected cases and sets their status or priority, all in one request. */
export function BulkEditDialog({ open, onClose, api, folders, caseIds, onDone }: BulkEditDialogProps) {
  const t = useTranslations("testCases.bulk");
  const tEnums = useTranslations("testCases.enums");
  const [pending, startTransition] = useTransition();
  const [error, setError] = useState<ActionErrorDescription | null>(null);
  const [nothing, setNothing] = useState(false);
  const rows = flattenFolderTree(buildFolderTree(folders));

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const data = new FormData(event.currentTarget);
    const folder = String(data.get("folder") ?? KEEP);
    const status = String(data.get("status") ?? KEEP);
    const priority = String(data.get("priority") ?? KEEP);

    if (folder === KEEP && status === KEEP && priority === KEEP) {
      setNothing(true);
      return;
    }
    setNothing(false);
    setError(null);

    startTransition(async () => {
      try {
        const result = await api.bulkUpdate({
          case_ids: [...caseIds],
          ...(folder === KEEP ? {} : { folder_id: folder === ROOT ? null : folder }),
          ...(status === KEEP ? {} : { status: status as Status }),
          ...(priority === KEEP ? {} : { priority: priority as Priority }),
        });
        onDone(result.updated);
      } catch (cause) {
        setError(describeActionError(cause));
      }
    });
  }

  return (
    <Dialog open={open} onClose={onClose} title={t("title", { count: caseIds.length })} description={t("description")}>
      <form onSubmit={handleSubmit} noValidate className="flex flex-col gap-4">
        <ActionFeedback feedback={error ? { tone: "danger", error } : null} />
        {nothing ? <Alert tone="danger">{t("nothing")}</Alert> : null}
        <SelectField
          label={t("folder")}
          name="folder"
          defaultValue={KEEP}
          options={[
            { value: KEEP, label: t("keep") },
            { value: ROOT, label: t("root") },
            ...rows.map((node) => ({
              value: node.folder.id,
              label: `${"\u2003".repeat(node.depth)}${node.folder.name}`,
            })),
          ]}
        />
        <SelectField
          label={t("status")}
          name="status"
          defaultValue={KEEP}
          options={[
            { value: KEEP, label: t("keep") },
            ...STATUSES.map((value) => ({ value, label: tEnums(`status.${value}`) })),
          ]}
        />
        <SelectField
          label={t("priority")}
          name="priority"
          defaultValue={KEEP}
          options={[
            { value: KEEP, label: t("keep") },
            ...PRIORITIES.map((value) => ({ value, label: tEnums(`priority.${value}`) })),
          ]}
        />
        <div className="flex flex-wrap justify-end gap-3">
          <Button variant="secondary" onClick={onClose}>
            {t("cancel")}
          </Button>
          <Button type="submit" disabled={pending}>
            {pending ? t("applying") : t("apply")}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
