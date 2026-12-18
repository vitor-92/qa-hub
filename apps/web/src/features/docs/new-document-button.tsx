"use client";

import { useState, type FormEvent } from "react";
import { useRouter } from "next/navigation";
import { Plus } from "lucide-react";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { SelectField } from "@/components/ui/select-field";
import { TextField } from "@/components/ui/text-field";
import { DOCUMENT_KINDS, documentsApi, type DocKind } from "@/lib/api/documents";

import { ActionFeedback, type Feedback } from "../settings/action-feedback";
import { failure } from "../test-cycles/feedback";

import { documentHref } from "./docs";

interface NewDocumentButtonProps {
  workspaceId: string;
  projects: readonly { id: string; key: string; name: string }[];
  defaultProjectId: string | null;
}

/** Creates a blank document and opens it in the editor. */
export function NewDocumentButton({ workspaceId, projects, defaultProjectId }: NewDocumentButtonProps) {
  const t = useTranslations("docs");
  const router = useRouter();
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<Feedback>(null);

  async function create(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const data = new FormData(event.currentTarget);
    const title = String(data.get("title") ?? "").trim();
    const kind = String(data.get("kind") ?? "test_plan") as DocKind;
    const project = String(data.get("project") ?? "");
    setBusy(true);
    setFeedback(null);
    try {
      const document = await documentsApi(workspaceId).create({
        title,
        kind,
        project_id: project || null,
        body: `# ${title}\n\n`,
      });
      router.push(documentHref(document.id));
    } catch (error) {
      setFeedback(failure(error));
      setBusy(false);
    }
  }

  return (
    <>
      <Button onClick={() => setOpen(true)}>
        <Plus aria-hidden className="size-4" />
        {t("new")}
      </Button>
      <Dialog open={open} onClose={() => setOpen(false)} title={t("newTitle")} description={t("newDescription")}>
        <form onSubmit={create} className="flex flex-col gap-4">
          <TextField name="title" label={t("titleField")} required maxLength={200} autoFocus />
          <SelectField
            name="kind"
            label={t("kindField")}
            defaultValue="test_plan"
            options={DOCUMENT_KINDS.map((kind) => ({ value: kind, label: t(`kinds.${kind}`) }))}
          />
          <SelectField
            name="project"
            label={t("projectField")}
            defaultValue={defaultProjectId ?? ""}
            options={[
              { value: "", label: t("noProject") },
              ...projects.map((project) => ({ value: project.id, label: `${project.key} – ${project.name}` })),
            ]}
          />
          <ActionFeedback feedback={feedback} />
          <div className="flex justify-end gap-2">
            <Button variant="secondary" onClick={() => setOpen(false)} disabled={busy}>
              {t("cancel")}
            </Button>
            <Button type="submit" disabled={busy}>
              {t("create")}
            </Button>
          </div>
        </form>
      </Dialog>
    </>
  );
}
