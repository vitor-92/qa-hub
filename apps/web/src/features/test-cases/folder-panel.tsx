"use client";

import { useId, useState, useTransition, type FormEvent } from "react";
import type { Route } from "next";
import Link from "next/link";
import { ChevronDown, ChevronRight, Ellipsis, Folder, FolderPlus, Inbox, Layers } from "lucide-react";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { Menu } from "@/components/ui/menu";
import { SelectField } from "@/components/ui/select-field";
import { TextField } from "@/components/ui/text-field";
import type { TestFolder, TestLibraryApi } from "@/lib/api";
import { cn } from "@/lib/cn";

import { describeActionError, type ActionErrorDescription } from "../settings/action-error";
import { ActionFeedback, type Feedback } from "../settings/action-feedback";

import { buildFolderTree, flattenFolderTree, moveTargets } from "./folder-tree";

const NAME_MAX_LENGTH = 120;

type FolderDialogState =
  | { kind: "create"; parent: TestFolder | null }
  | { kind: "rename"; folder: TestFolder }
  | { kind: "move"; folder: TestFolder }
  | { kind: "delete"; folder: TestFolder }
  | null;

interface FolderPanelProps {
  api: TestLibraryApi;
  folders: readonly TestFolder[];
  /** The folder filter of the list: `null` for every case, `"root"` for cases without a folder. */
  selected: string | null;
  canWrite: boolean;
  hrefFor: (folder: string | null) => string;
  /** Called after a change was saved, with what to tell the user. */
  onChanged: (feedback: Feedback, deletedFolderId?: string) => void;
}

/** The project's folders as a tree: pick one to filter the list, and create, rename, move or delete folders. */
export function FolderPanel({ api, folders, selected, canWrite, hrefFor, onChanged }: FolderPanelProps) {
  const t = useTranslations("testCases.folders");
  const headingId = useId();
  const [collapsed, setCollapsed] = useState<ReadonlySet<string>>(new Set());
  const [dialog, setDialog] = useState<FolderDialogState>(null);

  const rows = flattenFolderTree(buildFolderTree(folders), (id) => !collapsed.has(id));

  function toggle(folderId: string) {
    const next = new Set(collapsed);
    if (!next.delete(folderId)) {
      next.add(folderId);
    }
    setCollapsed(next);
  }

  const linkClass = (isCurrent: boolean) =>
    cn(
      "flex min-w-0 flex-1 items-center gap-2 rounded-md px-2 py-1.5 text-sm transition-colors",
      isCurrent ? "bg-accent-soft font-medium text-fg" : "text-fg-muted hover:bg-surface-raised hover:text-fg",
    );

  return (
    <>
      <nav aria-labelledby={headingId} className="rounded-xl border border-line bg-surface p-3">
        <div className="mb-2 flex items-center justify-between gap-2 px-1">
          <h2 id={headingId} className="text-xs font-semibold uppercase tracking-wider text-fg-subtle">
            {t("heading")}
          </h2>
          {canWrite ? (
            <button
              type="button"
              onClick={() => setDialog({ kind: "create", parent: null })}
              className="flex items-center gap-1 rounded-md px-1.5 py-1 text-xs font-medium text-accent hover:bg-surface-raised"
            >
              <FolderPlus aria-hidden className="size-3.5" />
              {t("new")}
            </button>
          ) : null}
        </div>

        <ul className="flex flex-col gap-0.5">
          <li className="flex">
            <Link
              href={hrefFor(null) as Route}
              aria-current={selected === null ? "page" : undefined}
              className={linkClass(selected === null)}
            >
              <Layers aria-hidden className="size-4 shrink-0" />
              <span className="truncate">{t("all")}</span>
            </Link>
          </li>
          <li className="flex">
            <Link
              href={hrefFor("root") as Route}
              aria-current={selected === "root" ? "page" : undefined}
              className={linkClass(selected === "root")}
            >
              <Inbox aria-hidden className="size-4 shrink-0" />
              <span className="truncate">{t("root")}</span>
            </Link>
          </li>
        </ul>

        {rows.length > 0 ? <hr className="my-2 border-line" /> : null}

        <ul className="flex flex-col gap-0.5">
          {rows.map(({ folder, depth, children, totalCases }) => {
            const isCurrent = selected === folder.id;
            const isCollapsed = collapsed.has(folder.id);
            return (
              <li
                key={folder.id}
                className="group flex items-center gap-0.5"
                style={{ paddingLeft: `${depth * 0.875}rem` }}
              >
                {children.length > 0 ? (
                  <button
                    type="button"
                    aria-expanded={!isCollapsed}
                    aria-label={t(isCollapsed ? "expand" : "collapse", { name: folder.name })}
                    onClick={() => toggle(folder.id)}
                    className="grid size-6 shrink-0 place-items-center rounded text-fg-subtle hover:bg-surface-raised hover:text-fg"
                  >
                    {isCollapsed ? (
                      <ChevronRight aria-hidden className="size-3.5" />
                    ) : (
                      <ChevronDown aria-hidden className="size-3.5" />
                    )}
                  </button>
                ) : (
                  <span className="size-6 shrink-0" />
                )}
                <Link
                  href={hrefFor(folder.id) as Route}
                  aria-current={isCurrent ? "page" : undefined}
                  className={linkClass(isCurrent)}
                >
                  <Folder aria-hidden className="size-4 shrink-0" />
                  <span className="min-w-0 flex-1 truncate">{folder.name}</span>
                  <span aria-hidden className="font-mono text-xs text-fg-subtle">
                    {totalCases}
                  </span>
                  <span className="sr-only">({t("caseCount", { count: totalCases })})</span>
                </Link>
                {canWrite ? (
                  <Menu
                    label={t("actions", { name: folder.name })}
                    trigger={<Ellipsis aria-hidden className="size-4" />}
                    items={[
                      {
                        id: "new",
                        label: t("newSubfolder"),
                        onSelect: () => setDialog({ kind: "create", parent: folder }),
                      },
                      { id: "rename", label: t("rename"), onSelect: () => setDialog({ kind: "rename", folder }) },
                      { id: "move", label: t("move"), onSelect: () => setDialog({ kind: "move", folder }) },
                      {
                        id: "delete",
                        label: t("delete"),
                        tone: "danger",
                        onSelect: () => setDialog({ kind: "delete", folder }),
                      },
                    ]}
                  />
                ) : null}
              </li>
            );
          })}
        </ul>
      </nav>
      <FolderDialog
        api={api}
        folders={folders}
        state={dialog}
        onClose={() => setDialog(null)}
        onDone={(feedback, deletedFolderId) => {
          setDialog(null);
          onChanged(feedback, deletedFolderId);
        }}
      />
    </>
  );
}

interface FolderDialogProps {
  api: TestLibraryApi;
  folders: readonly TestFolder[];
  state: FolderDialogState;
  onClose: () => void;
  onDone: (feedback: Feedback, deletedFolderId?: string) => void;
}

function FolderDialog({ api, folders, state, onClose, onDone }: FolderDialogProps) {
  const t = useTranslations("testCases.folders");

  const title =
    state === null
      ? ""
      : state.kind === "create"
        ? state.parent
          ? t("createInTitle", { name: state.parent.name })
          : t("createTitle")
        : state.kind === "rename"
          ? t("renameTitle")
          : state.kind === "move"
            ? t("moveTitle", { name: state.folder.name })
            : t("deleteTitle", { name: state.folder.name });

  return (
    <Dialog
      open={state !== null}
      onClose={onClose}
      title={title}
      description={state?.kind === "delete" ? t("deleteBody") : undefined}
    >
      {state === null ? null : state.kind === "create" || state.kind === "rename" ? (
        <FolderNameForm
          // Fresh state each time the dialog opens for another folder.
          key={state.kind === "create" ? `create-${state.parent?.id ?? "top"}` : `rename-${state.folder.id}`}
          initialName={state.kind === "rename" ? state.folder.name : ""}
          submitLabel={state.kind === "create" ? t("create") : t("save")}
          onCancel={onClose}
          onSubmit={async (name) => {
            if (state.kind === "create") {
              await api.createFolder({ name, parent_id: state.parent?.id ?? null });
              onDone({ tone: "success", message: t("feedback.created", { name }) });
            } else {
              await api.renameFolder(state.folder.id, name);
              onDone({ tone: "success", message: t("feedback.renamed", { name }) });
            }
          }}
        />
      ) : state.kind === "move" ? (
        <MoveFolderForm
          key={state.folder.id}
          api={api}
          folders={folders}
          folder={state.folder}
          onCancel={onClose}
          onDone={onDone}
        />
      ) : (
        <DeleteFolderForm key={state.folder.id} api={api} folder={state.folder} onCancel={onClose} onDone={onDone} />
      )}
    </Dialog>
  );
}

function useSubmit() {
  const [pending, startTransition] = useTransition();
  const [error, setError] = useState<ActionErrorDescription | null>(null);

  function run(action: () => Promise<void>) {
    setError(null);
    startTransition(async () => {
      try {
        await action();
      } catch (cause) {
        // A plain conflict on a folder is a sibling with the same name.
        setError(describeActionError(cause, { conflict: "folderNameTaken" }));
      }
    });
  }

  return { pending, error, run };
}

function DialogButtons({
  pending,
  submitLabel,
  onCancel,
  danger = false,
}: {
  pending: boolean;
  submitLabel: string;
  onCancel: () => void;
  danger?: boolean;
}) {
  const t = useTranslations("testCases.folders");
  return (
    <div className="flex flex-wrap justify-end gap-3">
      <Button variant="secondary" onClick={onCancel}>
        {t("cancel")}
      </Button>
      <Button type="submit" variant={danger ? "danger" : "primary"} disabled={pending}>
        {pending ? t("saving") : submitLabel}
      </Button>
    </div>
  );
}

function FolderNameForm({
  initialName,
  submitLabel,
  onCancel,
  onSubmit,
}: {
  initialName: string;
  submitLabel: string;
  onCancel: () => void;
  onSubmit: (name: string) => Promise<void>;
}) {
  const t = useTranslations("testCases.folders");
  const { pending, error, run } = useSubmit();
  const [nameError, setNameError] = useState<string | undefined>();

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const name = String(new FormData(event.currentTarget).get("name") ?? "").trim();
    const problem = !name
      ? t("nameRequired")
      : name.length > NAME_MAX_LENGTH
        ? t("nameTooLong")
        : name.includes("/")
          ? t("nameSlash")
          : undefined;
    setNameError(problem);
    if (!problem) {
      run(() => onSubmit(name));
    }
  }

  return (
    <form onSubmit={handleSubmit} noValidate className="flex flex-col gap-4">
      <ActionFeedback feedback={error ? { tone: "danger", error } : null} />
      <TextField
        label={t("nameLabel")}
        name="name"
        defaultValue={initialName}
        autoComplete="off"
        autoFocus
        maxLength={NAME_MAX_LENGTH}
        hint={t("nameHint")}
        error={nameError}
      />
      <DialogButtons pending={pending} submitLabel={submitLabel} onCancel={onCancel} />
    </form>
  );
}

function MoveFolderForm({
  api,
  folders,
  folder,
  onCancel,
  onDone,
}: {
  api: TestLibraryApi;
  folders: readonly TestFolder[];
  folder: TestFolder;
  onCancel: () => void;
  onDone: (feedback: Feedback) => void;
}) {
  const t = useTranslations("testCases.folders");
  const { pending, error, run } = useSubmit();
  const targets = moveTargets(folders, folder.id);

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const parent = String(new FormData(event.currentTarget).get("parent") ?? "");
    run(async () => {
      await api.moveFolder(folder.id, { parent_id: parent || null });
      onDone({ tone: "success", message: t("feedback.moved", { name: folder.name }) });
    });
  }

  return (
    <form onSubmit={handleSubmit} noValidate className="flex flex-col gap-4">
      <ActionFeedback feedback={error ? { tone: "danger", error } : null} />
      <SelectField
        label={t("moveLabel")}
        name="parent"
        defaultValue={folder.parent_id ?? ""}
        options={[
          { value: "", label: t("topLevel") },
          ...targets.map((node) => ({
            value: node.folder.id,
            label: `${"\u2003".repeat(node.depth)}${node.folder.name}`,
          })),
        ]}
      />
      <DialogButtons pending={pending} submitLabel={t("moveAction")} onCancel={onCancel} />
    </form>
  );
}

function DeleteFolderForm({
  api,
  folder,
  onCancel,
  onDone,
}: {
  api: TestLibraryApi;
  folder: TestFolder;
  onCancel: () => void;
  onDone: (feedback: Feedback, deletedFolderId?: string) => void;
}) {
  const t = useTranslations("testCases.folders");
  const { pending, error, run } = useSubmit();

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    run(async () => {
      await api.deleteFolder(folder.id);
      onDone({ tone: "success", message: t("feedback.deleted", { name: folder.name }) }, folder.id);
    });
  }

  return (
    <form onSubmit={handleSubmit} className="flex flex-col gap-4">
      <ActionFeedback feedback={error ? { tone: "danger", error } : null} />
      <DialogButtons pending={pending} submitLabel={t("deleteAction")} onCancel={onCancel} danger />
    </form>
  );
}
