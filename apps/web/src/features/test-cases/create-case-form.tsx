"use client";

import { useMemo, useState, type FormEvent } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { testLibraryApi, type TestFolder } from "@/lib/api";

import { DetailsEditor, LinksEditor, StepsEditor } from "./case-editor";
import { casePath } from "./case-key";
import { createKeyFactory, draftToFields, emptyDraft } from "./draft";
import { SaveFailure } from "./save-failure";
import { useCaseSave } from "./use-case-save";

interface CreateCaseFormProps {
  workspaceId: string;
  projectId: string;
  folders: TestFolder[];
  members: { id: string; name: string }[];
  folderId: string | null;
}

/** A new case: details, steps and links on one page. */
export function CreateCaseForm({ workspaceId, projectId, folders, members, folderId }: CreateCaseFormProps) {
  const t = useTranslations("testCases.create");
  const router = useRouter();
  const newKey = useMemo(() => createKeyFactory("new"), []);
  const [draft, setDraft] = useState(() => emptyDraft(newKey, folderId));
  const { pending, errors, failure, submit } = useCaseSave();

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    submit(
      draft,
      async () => {
        const created = await testLibraryApi(workspaceId, projectId).createCase(draftToFields(draft));
        router.push(casePath(created.key));
      },
      () => {
        // Every section is on this page; move focus to the first field with a problem.
        requestAnimationFrame(() => document.querySelector<HTMLElement>("[aria-invalid=true]")?.focus());
      },
    );
  }

  return (
    <form onSubmit={handleSubmit} noValidate className="flex flex-col gap-8">
      <SaveFailure failure={failure} />
      <section aria-labelledby="create-details" className="flex flex-col gap-4">
        <h2 id="create-details" className="text-base font-semibold text-fg">
          {t("details")}
        </h2>
        <DetailsEditor
          draft={draft}
          onChange={setDraft}
          readOnly={false}
          errors={errors}
          folders={folders}
          members={members}
        />
      </section>
      <section aria-labelledby="create-steps" className="flex flex-col gap-4">
        <h2 id="create-steps" className="text-base font-semibold text-fg">
          {t("steps")}
        </h2>
        <StepsEditor draft={draft} onChange={setDraft} readOnly={false} errors={errors} newKey={newKey} />
      </section>
      <section aria-labelledby="create-links" className="flex flex-col gap-4">
        <h2 id="create-links" className="text-base font-semibold text-fg">
          {t("links")}
        </h2>
        <LinksEditor draft={draft} onChange={setDraft} readOnly={false} errors={errors} newKey={newKey} />
      </section>
      <div className="sticky bottom-0 -mx-1 flex flex-wrap justify-end gap-3 border-t border-line bg-canvas/95 px-1 py-4">
        <Link
          href="/tests/cases"
          className="inline-flex items-center rounded-lg border border-line-strong bg-surface-raised px-4 py-2.5 text-sm font-semibold text-fg hover:border-fg-subtle"
        >
          {t("cancel")}
        </Link>
        <Button type="submit" disabled={pending}>
          {pending ? t("creating") : t("submit")}
        </Button>
      </div>
    </form>
  );
}
