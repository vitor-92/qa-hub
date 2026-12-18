"use client";

import { useState, useTransition } from "react";
import { useRouter } from "next/navigation";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Dialog } from "@/components/ui/dialog";
import { workspacesApi, type Member, type Role } from "@/lib/api";

import { describeActionError } from "../settings/action-error";
import { ActionFeedback, type Feedback } from "../settings/action-feedback";

import { AddMemberForm } from "./add-member-form";
import { addableRoles, memberActions, type Viewer } from "./member-actions";

export interface MemberRow extends Member {
  /** Join date, already formatted for the user's locale. */
  joinedLabel: string;
}

interface MembersSectionProps {
  workspace: { id: string; name: string };
  viewer: Viewer;
  members: readonly MemberRow[];
}

/** Members of the active workspace, with the actions the viewer's role allows. */
export function MembersSection({ workspace, viewer, members }: MembersSectionProps) {
  const t = useTranslations("settings.members");
  const router = useRouter();
  const [feedback, setFeedback] = useState<Feedback>(null);
  const [removing, setRemoving] = useState<MemberRow | null>(null);
  const [removePending, startRemove] = useTransition();
  const roles = addableRoles(viewer);

  /** Shows the outcome and reloads the server data behind the page. */
  function finish(next: Feedback) {
    setFeedback(next);
    if (next?.tone === "success") {
      router.refresh();
    }
  }

  function confirmRemove() {
    const member = removing;
    if (!member) {
      return;
    }
    const leaving = member.user_id === viewer.userId;
    startRemove(async () => {
      try {
        await workspacesApi.removeMember(workspace.id, member.user_id);
        setRemoving(null);
        if (leaving) {
          // This workspace is gone for us; the shell falls back to another one.
          router.replace("/");
          router.refresh();
          return;
        }
        finish({ tone: "success", message: t("feedback.removed", { name: member.name }) });
      } catch (error) {
        setRemoving(null);
        finish({ tone: "danger", error: describeActionError(error, { notFound: "memberNotFound" }) });
      }
    });
  }

  const leaving = removing?.user_id === viewer.userId;

  return (
    <div className="flex flex-col gap-6">
      {roles.length > 0 ? (
        <Card title={t("add.title")} description={t("add.description")}>
          <AddMemberForm workspaceId={workspace.id} roles={roles} onDone={finish} />
        </Card>
      ) : (
        <p className="text-sm text-fg-muted">{t("readOnly")}</p>
      )}

      <ActionFeedback feedback={feedback} />

      <div className="overflow-x-auto rounded-xl border border-line bg-surface">
        <table className="w-full min-w-[40rem] text-left text-sm">
          <caption className="sr-only">{t("tableLabel", { workspace: workspace.name })}</caption>
          <thead className="border-b border-line text-xs text-fg-subtle">
            <tr>
              <th scope="col" className="px-4 py-3 font-medium">
                {t("columns.name")}
              </th>
              <th scope="col" className="px-4 py-3 font-medium">
                {t("columns.email")}
              </th>
              <th scope="col" className="px-4 py-3 font-medium">
                {t("columns.role")}
              </th>
              <th scope="col" className="px-4 py-3 font-medium">
                {t("columns.joined")}
              </th>
              <th scope="col" className="px-4 py-3 font-medium">
                <span className="sr-only">{t("columns.actions")}</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {members.map((member) => (
              <MemberTableRow
                // Keyed by role too, so the picker resets after a refresh.
                key={`${member.user_id}:${member.role}`}
                member={member}
                viewer={viewer}
                workspace={workspace}
                onDone={finish}
                onRemove={() => setRemoving(member)}
              />
            ))}
          </tbody>
        </table>
      </div>

      <Dialog
        open={removing !== null}
        onClose={() => setRemoving(null)}
        title={
          leaving
            ? t("leaveDialog.title", { workspace: workspace.name })
            : t("removeDialog.title", { name: removing?.name ?? "" })
        }
        description={
          leaving
            ? t("leaveDialog.body")
            : t("removeDialog.body", { name: removing?.name ?? "", workspace: workspace.name })
        }
      >
        <div className="flex flex-wrap justify-end gap-3">
          <Button variant="secondary" onClick={() => setRemoving(null)}>
            {leaving ? t("leaveDialog.cancel") : t("removeDialog.cancel")}
          </Button>
          <Button variant="danger" onClick={confirmRemove} disabled={removePending}>
            {leaving ? t("leaveDialog.confirm") : t("removeDialog.confirm")}
          </Button>
        </div>
      </Dialog>
    </div>
  );
}

interface MemberTableRowProps {
  member: MemberRow;
  viewer: Viewer;
  workspace: { id: string; name: string };
  onDone: (feedback: Feedback) => void;
  onRemove: () => void;
}

function MemberTableRow({ member, viewer, workspace, onDone, onRemove }: MemberTableRowProps) {
  const t = useTranslations("settings.members");
  const tRoles = useTranslations("roles");
  const actions = memberActions(viewer, member);
  const [role, setRole] = useState<Role>(member.role);
  const [pending, startTransition] = useTransition();

  function saveRole() {
    startTransition(async () => {
      try {
        const updated = await workspacesApi.changeRole(workspace.id, member.user_id, role);
        onDone({
          tone: "success",
          message: t("feedback.roleChanged", { name: updated.name, role: tRoles(updated.role) }),
        });
      } catch (error) {
        setRole(member.role);
        onDone({ tone: "danger", error: describeActionError(error, { notFound: "memberNotFound" }) });
      }
    });
  }

  return (
    <tr className="border-b border-line last:border-b-0">
      <th scope="row" className="px-4 py-3 font-medium text-fg">
        {member.name}
        {actions.isSelf ? <span className="ml-2 text-xs font-normal text-fg-subtle">({t("you")})</span> : null}
      </th>
      <td className="px-4 py-3 text-fg-muted">{member.email}</td>
      <td className="px-4 py-3">
        {actions.canChangeRole ? (
          <div className="flex items-center gap-2">
            <select
              aria-label={t("roleLabel", { name: member.name })}
              value={role}
              onChange={(event) => setRole(event.target.value as Role)}
              disabled={pending}
              className="rounded-lg border border-line-strong bg-canvas px-2.5 py-1.5 text-sm text-fg transition-colors hover:border-fg-subtle disabled:opacity-60"
            >
              {actions.roleOptions.map((option) => (
                <option key={option} value={option}>
                  {tRoles(option)}
                </option>
              ))}
            </select>
            {role !== member.role ? (
              <Button
                size="sm"
                onClick={saveRole}
                disabled={pending}
                aria-label={t("saveRoleLabel", { name: member.name })}
              >
                {pending ? t("saving") : t("saveRole")}
              </Button>
            ) : null}
          </div>
        ) : (
          <span className="text-fg">{tRoles(member.role)}</span>
        )}
      </td>
      <td className="px-4 py-3 text-fg-muted">{member.joinedLabel}</td>
      <td className="px-4 py-3 text-right">
        {actions.canRemove ? (
          <Button
            variant="ghost"
            size="sm"
            onClick={onRemove}
            aria-label={
              actions.isSelf
                ? t("leaveLabel", { workspace: workspace.name })
                : t("removeLabel", { name: member.name })
            }
          >
            {actions.isSelf ? t("leave") : t("remove")}
          </Button>
        ) : null}
      </td>
    </tr>
  );
}
