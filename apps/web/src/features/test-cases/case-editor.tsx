"use client";

import type { ReactNode } from "react";
import { ArrowDown, ArrowUp, Plus, Trash2 } from "lucide-react";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { SelectField } from "@/components/ui/select-field";
import { TextField } from "@/components/ui/text-field";
import { TextareaField } from "@/components/ui/textarea-field";
import type { LinkKind, TestFolder } from "@/lib/api";

import {
  emptyLink,
  emptyStep,
  isBlankLink,
  isBlankStep,
  requestIndexes,
  type CaseDraft,
  type KeyFactory,
  type LinkDraft,
  type StepDraft,
} from "./draft";
import { buildFolderTree, flattenFolderTree } from "./folder-tree";
import { insertItem, moveItem, removeItem, updateItem } from "./list-edit";
import { AUTOMATIONS, CASE_TYPES, LINK_KINDS, PRIORITIES, STATUSES } from "./options";

/** Problems to show next to fields, keyed by the API's field names (`title`, `steps[0].action`). */
export type FieldErrors = Readonly<Record<string, string>>;

interface EditorProps {
  draft: CaseDraft;
  onChange: (draft: CaseDraft) => void;
  readOnly: boolean;
  errors: FieldErrors;
}

interface DetailsEditorProps extends EditorProps {
  folders: readonly TestFolder[];
  members: readonly { id: string; name: string }[];
}

/** Title, description and classification of a case. */
export function DetailsEditor({ draft, onChange, readOnly, errors, folders, members }: DetailsEditorProps) {
  const t = useTranslations("testCases.form");
  const tEnums = useTranslations("testCases.enums");
  const set = <K extends keyof CaseDraft>(field: K, value: CaseDraft[K]) => onChange({ ...draft, [field]: value });
  const folderRows = flattenFolderTree(buildFolderTree(folders));

  return (
    <fieldset disabled={readOnly} className="flex min-w-0 flex-col gap-5">
      <legend className="sr-only">{t("detailsLegend")}</legend>
      <TextField
        label={t("title")}
        name="title"
        value={draft.title}
        onChange={(event) => set("title", event.target.value)}
        maxLength={255}
        required
        error={errors.title}
      />
      <div className="grid gap-5 md:grid-cols-2">
        <TextareaField
          label={t("objective")}
          name="objective"
          value={draft.objective}
          onChange={(event) => set("objective", event.target.value)}
          rows={4}
          error={errors.objective}
        />
        <TextareaField
          label={t("preconditions")}
          name="preconditions"
          value={draft.preconditions}
          onChange={(event) => set("preconditions", event.target.value)}
          rows={4}
          error={errors.preconditions}
        />
      </div>
      <div className="grid gap-5 sm:grid-cols-2 lg:grid-cols-4">
        <SelectField
          label={t("priority")}
          name="priority"
          value={draft.priority}
          onChange={(event) => set("priority", event.target.value as CaseDraft["priority"])}
          options={PRIORITIES.map((value) => ({ value, label: tEnums(`priority.${value}`) }))}
        />
        <SelectField
          label={t("status")}
          name="status"
          value={draft.status}
          onChange={(event) => set("status", event.target.value as CaseDraft["status"])}
          options={STATUSES.map((value) => ({ value, label: tEnums(`status.${value}`) }))}
        />
        <SelectField
          label={t("type")}
          name="type"
          value={draft.type}
          onChange={(event) => set("type", event.target.value as CaseDraft["type"])}
          options={CASE_TYPES.map((value) => ({ value, label: tEnums(`type.${value}`) }))}
        />
        <SelectField
          label={t("automation")}
          name="automation"
          value={draft.automation}
          onChange={(event) => set("automation", event.target.value as CaseDraft["automation"])}
          options={AUTOMATIONS.map((value) => ({ value, label: tEnums(`automation.${value}`) }))}
        />
      </div>
      <div className="grid gap-5 sm:grid-cols-2 lg:grid-cols-4">
        <SelectField
          label={t("folder")}
          name="folder"
          value={draft.folderId}
          onChange={(event) => set("folderId", event.target.value)}
          options={[
            { value: "", label: t("noFolder") },
            ...folderRows.map((node) => ({
              value: node.folder.id,
              label: `${"\u2003".repeat(node.depth)}${node.folder.name}`,
            })),
          ]}
        />
        <SelectField
          label={t("owner")}
          name="owner"
          value={draft.ownerId}
          onChange={(event) => set("ownerId", event.target.value)}
          options={[
            { value: "", label: t("noOwner") },
            ...members.map((member) => ({ value: member.id, label: member.name })),
          ]}
        />
        <TextField
          label={t("estimate")}
          name="estimate"
          inputMode="numeric"
          value={draft.estimate}
          onChange={(event) => set("estimate", event.target.value)}
          hint={t("estimateHint")}
          error={errors.estimated_minutes}
        />
        <TextField
          label={t("labels")}
          name="labels"
          value={draft.labels}
          onChange={(event) => set("labels", event.target.value)}
          hint={t("labelsHint")}
          error={errors.labels}
        />
      </div>
    </fieldset>
  );
}

interface ListEditorProps extends EditorProps {
  newKey: KeyFactory;
}

/** The ordered steps of a case: each with an action, test data and an expected result. */
export function StepsEditor({ draft, onChange, readOnly, errors, newKey }: ListEditorProps) {
  const t = useTranslations("testCases.steps");
  const steps = draft.steps;
  const indexes = requestIndexes(steps, isBlankStep);
  const setSteps = (next: StepDraft[]) => onChange({ ...draft, steps: next });
  const errorAt = (index: number, field: keyof StepDraft) => {
    const at = indexes[index];
    return at === null || at === undefined ? undefined : errors[`steps[${at}].${field}`];
  };

  return (
    <fieldset disabled={readOnly} className="flex min-w-0 flex-col gap-4">
      <legend className="sr-only">{t("legend")}</legend>
      {errors.steps ? <p className="text-sm text-danger">{errors.steps}</p> : null}
      {steps.length === 0 ? <p className="text-sm text-fg-muted">{t("empty")}</p> : null}
      <ol className="flex flex-col gap-3">
        {steps.map((step, index) => {
          const number = index + 1;
          return (
            <li
              key={step.key}
              aria-label={t("stepLabel", { number })}
              className="rounded-xl border border-line bg-surface p-4"
            >
              <div className="mb-3 flex items-center justify-between gap-2">
                <h3 className="font-mono text-xs font-semibold text-fg-subtle">{t("stepLabel", { number })}</h3>
                {readOnly ? null : (
                  <div className="flex items-center gap-1">
                    <IconButton
                      label={t("moveUp", { number })}
                      disabled={index === 0}
                      onClick={() => setSteps(moveItem(steps, index, -1))}
                      icon={<ArrowUp aria-hidden className="size-4" />}
                    />
                    <IconButton
                      label={t("moveDown", { number })}
                      disabled={index === steps.length - 1}
                      onClick={() => setSteps(moveItem(steps, index, 1))}
                      icon={<ArrowDown aria-hidden className="size-4" />}
                    />
                    <IconButton
                      label={t("insertBelow", { number })}
                      onClick={() => setSteps(insertItem(steps, index + 1, emptyStep(newKey())))}
                      icon={<Plus aria-hidden className="size-4" />}
                    />
                    <IconButton
                      label={t("remove", { number })}
                      onClick={() => setSteps(removeItem(steps, index))}
                      icon={<Trash2 aria-hidden className="size-4" />}
                      danger
                    />
                  </div>
                )}
              </div>
              <div className="grid gap-3 md:grid-cols-3">
                <TextareaField
                  label={t("action")}
                  value={step.action}
                  onChange={(event) =>
                    setSteps(updateItem(steps, index, (item) => ({ ...item, action: event.target.value })))
                  }
                  error={errorAt(index, "action")}
                />
                <TextareaField
                  label={t("testData")}
                  value={step.test_data}
                  onChange={(event) =>
                    setSteps(updateItem(steps, index, (item) => ({ ...item, test_data: event.target.value })))
                  }
                  error={errorAt(index, "test_data")}
                />
                <TextareaField
                  label={t("expected")}
                  value={step.expected_result}
                  onChange={(event) =>
                    setSteps(updateItem(steps, index, (item) => ({ ...item, expected_result: event.target.value })))
                  }
                  error={errorAt(index, "expected_result")}
                />
              </div>
            </li>
          );
        })}
      </ol>
      {readOnly ? null : (
        <div>
          <Button variant="secondary" onClick={() => setSteps([...steps, emptyStep(newKey())])}>
            <Plus aria-hidden className="size-4" />
            {t("add")}
          </Button>
        </div>
      )}
    </fieldset>
  );
}

/** Links from a case to Jira issues, Confluence pages and other documents. */
export function LinksEditor({ draft, onChange, readOnly, errors, newKey }: ListEditorProps) {
  const t = useTranslations("testCases.links");
  const tEnums = useTranslations("testCases.enums.linkKind");
  const links = draft.links;
  const indexes = requestIndexes(links, isBlankLink);
  const setLinks = (next: LinkDraft[]) => onChange({ ...draft, links: next });
  const errorAt = (index: number, field: "ref" | "title") => {
    const at = indexes[index];
    return at === null || at === undefined ? undefined : errors[`links[${at}].${field}`];
  };

  return (
    <fieldset disabled={readOnly} className="flex min-w-0 flex-col gap-4">
      <legend className="sr-only">{t("legend")}</legend>
      {links.length === 0 ? <p className="text-sm text-fg-muted">{t("empty")}</p> : null}
      <ul className="flex flex-col gap-3">
        {links.map((link, index) => {
          const number = index + 1;
          const update = (change: Partial<LinkDraft>) =>
            setLinks(updateItem(links, index, (item) => ({ ...item, ...change })));
          return (
            <li
              key={link.key}
              aria-label={t("linkLabel", { number })}
              className="grid items-start gap-3 rounded-xl border border-line bg-surface p-4 md:grid-cols-[11rem_minmax(0,1fr)_minmax(0,1fr)_auto]"
            >
              <SelectField
                label={t("kind")}
                value={link.kind}
                onChange={(event) => update({ kind: event.target.value as LinkKind })}
                options={LINK_KINDS.map((value) => ({ value, label: tEnums(value) }))}
              />
              <TextField
                label={t("ref")}
                name={`link-${number}-ref`}
                value={link.ref}
                placeholder={t(`placeholders.${link.kind}`)}
                onChange={(event) => update({ ref: event.target.value })}
                error={errorAt(index, "ref")}
              />
              <TextField
                label={t("linkTitle")}
                name={`link-${number}-title`}
                value={link.title}
                onChange={(event) => update({ title: event.target.value })}
                error={errorAt(index, "title")}
              />
              {readOnly ? null : (
                <div className="md:pt-7">
                  <IconButton
                    label={t("remove", { number })}
                    onClick={() => setLinks(removeItem(links, index))}
                    icon={<Trash2 aria-hidden className="size-4" />}
                    danger
                  />
                </div>
              )}
            </li>
          );
        })}
      </ul>
      {readOnly ? null : (
        <div>
          <Button variant="secondary" onClick={() => setLinks([...links, emptyLink(newKey())])}>
            <Plus aria-hidden className="size-4" />
            {t("add")}
          </Button>
        </div>
      )}
    </fieldset>
  );
}

function IconButton({
  label,
  icon,
  onClick,
  disabled = false,
  danger = false,
}: {
  label: string;
  icon: ReactNode;
  onClick: () => void;
  disabled?: boolean;
  danger?: boolean;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      disabled={disabled}
      onClick={onClick}
      className={
        danger
          ? "grid size-8 place-items-center rounded-md text-fg-subtle transition-colors hover:bg-danger-soft hover:text-danger disabled:opacity-40"
          : "grid size-8 place-items-center rounded-md text-fg-subtle transition-colors hover:bg-surface-raised hover:text-fg disabled:opacity-40"
      }
    >
      {icon}
    </button>
  );
}
