"use client";

import { useState, useTransition, type FormEvent } from "react";
import { useRouter } from "next/navigation";
import { Check, ChevronsUpDown } from "lucide-react";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { TextField } from "@/components/ui/text-field";
import { workspacesApi, type Role } from "@/lib/api";
import { cn } from "@/lib/cn";
import { selectWorkspace } from "@/lib/workspace/actions";

import { describeActionError, type ActionErrorDescription } from "../settings/action-error";
import { ActionFeedback } from "../settings/action-feedback";

export interface WorkspaceOption {
  id: string;
  name: string;
  role: Role;
}

interface WorkspaceSwitcherProps {
  workspaces: readonly WorkspaceOption[];
  activeWorkspaceId: string | null;
  /** `rail`: compact, centered under the navigation. `list`: a full-width row. */
  variant: "rail" | "list";
}

const NAME_MIN_LENGTH = 2;
const NAME_MAX_LENGTH = 80;

/** Shows the active workspace and opens a dialog to switch to another one or create one. */
export function WorkspaceSwitcher({ workspaces, activeWorkspaceId, variant }: WorkspaceSwitcherProps) {
  const t = useTranslations("account");
  const tRoles = useTranslations("roles");
  const router = useRouter();
  const [open, setOpen] = useState(false);
  const [pending, startTransition] = useTransition();
  const [nameError, setNameError] = useState<string | undefined>();
  const [error, setError] = useState<ActionErrorDescription | null>(null);

  const active = workspaces.find((workspace) => workspace.id === activeWorkspaceId);
  const activeName = active?.name ?? t("noWorkspace");

  function activate(workspaceId: string) {
    startTransition(async () => {
      await selectWorkspace(workspaceId);
      setOpen(false);
      router.refresh();
    });
  }

  function handleCreate(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = event.currentTarget;
    const name = String(new FormData(form).get("name") ?? "").trim();
    if (name.length < NAME_MIN_LENGTH || name.length > NAME_MAX_LENGTH) {
      setNameError(t("switcher.nameInvalid"));
      return;
    }
    setNameError(undefined);
    setError(null);

    startTransition(async () => {
      try {
        const workspace = await workspacesApi.create({ name });
        await selectWorkspace(workspace.id);
        form.reset();
        setOpen(false);
        router.refresh();
      } catch (cause) {
        setError(describeActionError(cause));
      }
    });
  }

  return (
    <>
      <button
        type="button"
        onClick={() => setOpen(true)}
        aria-haspopup="dialog"
        title={variant === "rail" ? activeName : undefined}
        className={cn(
          "flex items-center gap-1 rounded-lg text-left transition-colors hover:bg-surface-raised hover:text-fg",
          variant === "rail"
            ? "w-full justify-center px-1 py-1 text-[0.6875rem] font-medium text-fg-subtle"
            : "min-w-0 max-w-full px-1 py-0.5 text-xs text-fg-subtle",
        )}
      >
        <span className="sr-only">{t("switcher.current")}: </span>
        <span className="truncate">{activeName}</span>
        <ChevronsUpDown aria-hidden className="size-3 shrink-0" />
      </button>

      <Dialog
        open={open}
        onClose={() => setOpen(false)}
        title={t("switcher.title")}
        description={t("switcher.description")}
      >
        <ul aria-label={t("switcher.listLabel")} className="flex max-h-64 flex-col gap-1 overflow-y-auto">
          {workspaces.map((workspace) => {
            const isActive = workspace.id === activeWorkspaceId;
            return (
              <li key={workspace.id}>
                <button
                  type="button"
                  aria-current={isActive ? "true" : undefined}
                  disabled={pending}
                  onClick={() => (isActive ? setOpen(false) : activate(workspace.id))}
                  className={cn(
                    "flex w-full items-center gap-3 rounded-lg px-3 py-2.5 text-left text-sm transition-colors disabled:opacity-60",
                    isActive ? "bg-accent-soft text-fg" : "text-fg-muted hover:bg-surface-raised hover:text-fg",
                  )}
                >
                  <span className="min-w-0 flex-1 truncate font-medium">{workspace.name}</span>
                  <span className="text-xs text-fg-subtle">{tRoles(workspace.role)}</span>
                  {isActive ? (
                    <>
                      <Check aria-hidden className="size-4 text-accent" />
                      <span className="sr-only">({t("switcher.active")})</span>
                    </>
                  ) : null}
                </button>
              </li>
            );
          })}
        </ul>

        <hr className="my-5 border-line" />

        <form onSubmit={handleCreate} noValidate className="flex flex-col gap-3">
          <h3 className="text-sm font-semibold text-fg">{t("switcher.createTitle")}</h3>
          <ActionFeedback feedback={error ? { tone: "danger", error } : null} />
          <TextField
            label={t("switcher.nameLabel")}
            name="name"
            autoComplete="off"
            required
            hint={t("switcher.nameHint")}
            error={nameError}
          />
          <div className="flex flex-wrap justify-end gap-3">
            <Button variant="secondary" onClick={() => setOpen(false)}>
              {t("switcher.close")}
            </Button>
            <Button type="submit" disabled={pending}>
              {pending ? t("switcher.creating") : t("switcher.create")}
            </Button>
          </div>
        </form>
      </Dialog>
    </>
  );
}
