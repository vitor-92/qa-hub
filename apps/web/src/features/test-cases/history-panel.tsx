"use client";

import { useEffect, useId, useState, useTransition } from "react";
import { useTranslations } from "next-intl";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { SelectField } from "@/components/ui/select-field";
import type { CaseContent, TestCase, TestCaseVersionSummary, TestLibraryApi } from "@/lib/api";
import { cn } from "@/lib/cn";

import { describeActionError, type ActionErrorDescription } from "../settings/action-error";
import { ActionFeedback } from "../settings/action-feedback";

import { diffVersions, type DiffField, type FieldDiff, type FullContent, type LinkDiff, type StepDiff } from "./diff";

export interface VersionRow extends TestCaseVersionSummary {
  /** When the version was saved, already formatted for the user's locale. */
  createdLabel: string;
}

interface HistoryPanelProps {
  api: TestLibraryApi;
  caseId: string;
  versions: readonly VersionRow[];
  currentVersion: number;
  /** Only fetch snapshots once the tab is opened. */
  active: boolean;
  canRestore: boolean;
  memberNames: ReadonlyMap<string, string>;
  onRestored: (restored: TestCase) => void;
}

/** Every saved version of the case, a side-by-side comparison of any two, and restoring an old one. */
export function HistoryPanel({
  api,
  caseId,
  versions,
  currentVersion,
  active,
  canRestore,
  memberNames,
  onRestored,
}: HistoryPanelProps) {
  const t = useTranslations("testCases.history");
  const tChange = useTranslations("testCases.enums.change");
  const headingId = useId();
  const newest = versions[0]?.version ?? currentVersion;
  const [from, setFrom] = useState(versions[1]?.version ?? newest);
  const [to, setTo] = useState(newest);
  const [snapshots, setSnapshots] = useState<ReadonlyMap<number, CaseContent>>(new Map());
  const [loadError, setLoadError] = useState<ActionErrorDescription | null>(null);
  const [restoreError, setRestoreError] = useState<ActionErrorDescription | null>(null);
  const [pending, startTransition] = useTransition();

  // A new version (after a save or a restore) becomes the default right side.
  const [knownNewest, setKnownNewest] = useState(newest);
  if (knownNewest !== newest) {
    setKnownNewest(newest);
    setFrom(to);
    setTo(newest);
  }

  useEffect(() => {
    if (!active) {
      return;
    }
    const missing = [from, to].filter((version) => !snapshots.has(version));
    if (missing.length === 0) {
      return;
    }
    let cancelled = false;
    Promise.all(missing.map((version) => api.version(caseId, version)))
      .then((loaded) => {
        if (!cancelled) {
          setLoadError(null);
          setSnapshots((previous) => {
            const next = new Map(previous);
            for (const version of loaded) {
              next.set(version.version, version.content);
            }
            return next;
          });
        }
      })
      .catch((cause: unknown) => {
        if (!cancelled) {
          setLoadError(describeActionError(cause));
        }
      });
    return () => {
      cancelled = true;
    };
  }, [active, api, caseId, from, to, snapshots]);

  function restore(version: number) {
    setRestoreError(null);
    startTransition(async () => {
      try {
        onRestored(await api.restoreVersion(caseId, version, currentVersion));
      } catch (cause) {
        setRestoreError(describeActionError(cause));
      }
    });
  }

  const before = snapshots.get(from);
  const after = snapshots.get(to);
  const versionOptions = versions.map((version) => ({
    value: String(version.version),
    label: t("versionOption", { version: version.version, date: version.createdLabel }),
  }));

  return (
    <div className="flex flex-col gap-8">
      <section aria-labelledby={headingId}>
        <h2 id={headingId} className="mb-3 text-base font-semibold text-fg">
          {t("versionsTitle")}
        </h2>
        <ActionFeedback feedback={restoreError ? { tone: "danger", error: restoreError } : null} className="mb-3" />
        <div className="overflow-x-auto rounded-xl border border-line bg-surface">
          <table className="w-full min-w-[36rem] text-left text-sm">
            <thead className="border-b border-line text-xs text-fg-subtle">
              <tr>
                <th scope="col" className="px-4 py-3 font-medium">
                  {t("columns.version")}
                </th>
                <th scope="col" className="px-4 py-3 font-medium">
                  {t("columns.change")}
                </th>
                <th scope="col" className="px-4 py-3 font-medium">
                  {t("columns.author")}
                </th>
                <th scope="col" className="px-4 py-3 font-medium">
                  {t("columns.date")}
                </th>
                {canRestore ? (
                  <th scope="col" className="px-4 py-3 font-medium">
                    <span className="sr-only">{t("columns.actions")}</span>
                  </th>
                ) : null}
              </tr>
            </thead>
            <tbody>
              {versions.map((version) => (
                <tr key={version.version} className="border-b border-line last:border-b-0">
                  <th scope="row" className="whitespace-nowrap px-4 py-3 font-mono font-semibold text-fg">
                    v{version.version}
                    {version.version === currentVersion ? (
                      <Badge tone="accent" className="ml-2 font-sans">
                        <span className="sr-only"> </span>
                        {t("current")}
                      </Badge>
                    ) : null}
                  </th>
                  <td className="px-4 py-3 text-fg-muted">
                    {tChange(version.change)}
                    {version.restored_from ? ` ${t("restoredFrom", { version: version.restored_from })}` : ""}
                  </td>
                  <td className="px-4 py-3 text-fg-muted">{version.author?.name ?? t("unknownAuthor")}</td>
                  <td className="whitespace-nowrap px-4 py-3 text-fg-muted">{version.createdLabel}</td>
                  {canRestore ? (
                    <td className="px-4 py-3 text-right">
                      {version.version === currentVersion ? null : (
                        <Button
                          size="sm"
                          variant="ghost"
                          disabled={pending}
                          onClick={() => restore(version.version)}
                          aria-label={t("restoreLabel", { version: version.version })}
                        >
                          {t("restore")}
                        </Button>
                      )}
                    </td>
                  ) : null}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>

      {versions.length > 1 ? (
        <section aria-labelledby={`${headingId}-compare`} className="flex flex-col gap-4">
          <h2 id={`${headingId}-compare`} className="text-base font-semibold text-fg">
            {t("compareTitle")}
          </h2>
          <div className="grid max-w-xl gap-4 sm:grid-cols-2">
            <SelectField
              label={t("from")}
              value={String(from)}
              onChange={(event) => setFrom(Number(event.target.value))}
              options={versionOptions}
            />
            <SelectField
              label={t("to")}
              value={String(to)}
              onChange={(event) => setTo(Number(event.target.value))}
              options={versionOptions}
            />
          </div>
          <ActionFeedback feedback={loadError ? { tone: "danger", error: loadError } : null} />
          {before && after ? (
            <VersionComparison before={before} after={after} from={from} to={to} memberNames={memberNames} />
          ) : loadError ? null : (
            <p className="text-sm text-fg-muted" role="status">
              {t("loading")}
            </p>
          )}
        </section>
      ) : null}
    </div>
  );
}

const kindStyles: Record<StepDiff["kind"], string> = {
  same: "",
  added: "bg-success/10",
  removed: "bg-danger-soft",
  changed: "bg-warning/10",
};

function VersionComparison({
  before,
  after,
  from,
  to,
  memberNames,
}: {
  before: CaseContent;
  after: CaseContent;
  from: number;
  to: number;
  memberNames: ReadonlyMap<string, string>;
}) {
  const t = useTranslations("testCases.history");
  const tForm = useTranslations("testCases.form");
  const tEnums = useTranslations("testCases.enums");
  const [onlyChanges, setOnlyChanges] = useState(true);
  const diff = diffVersions(before, after);

  function show(field: DiffField, value: FullContent[DiffField]): string {
    if (value === null || value === "" || (Array.isArray(value) && value.length === 0)) {
      return "—";
    }
    switch (field) {
      case "priority":
        return tEnums(`priority.${value as FullContent["priority"]}`);
      case "status":
        return tEnums(`status.${value as FullContent["status"]}`);
      case "type":
        return tEnums(`type.${value as FullContent["type"]}`);
      case "automation":
        return tEnums(`automation.${value as FullContent["automation"]}`);
      case "labels":
        return (value as string[]).join(", ");
      case "estimated_minutes":
        return t("minutes", { count: value as number });
      case "owner_id":
        return memberNames.get(value as string) ?? t("formerMember");
      default:
        return String(value);
    }
  }

  const fieldLabel = (field: DiffField) =>
    field === "estimated_minutes" ? tForm("estimate") : field === "owner_id" ? tForm("owner") : tForm(field);

  const fields: FieldDiff[] = onlyChanges ? diff.fields.filter((item) => item.changed) : diff.fields;
  const steps = onlyChanges ? diff.steps.filter((item) => item.kind !== "same") : diff.steps;
  const links = onlyChanges ? diff.links.filter((item) => item.kind !== "same") : diff.links;
  const sideLabel = (version: number) => t("versionLabel", { version });

  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <p role="status" className="text-sm text-fg-muted">
          {diff.changed ? t("differences", { from, to }) : t("identical", { from, to })}
        </p>
        <label className="flex items-center gap-2 text-sm text-fg-muted">
          <input
            type="checkbox"
            className="size-4 accent-[var(--qa-accent)]"
            checked={onlyChanges}
            onChange={(event) => setOnlyChanges(event.target.checked)}
          />
          {t("onlyChanges")}
        </label>
      </div>

      {fields.length > 0 ? (
        <div className="overflow-x-auto rounded-xl border border-line bg-surface">
          <table className="w-full min-w-[36rem] table-fixed text-left text-sm">
            <caption className="sr-only">{t("fieldsCaption")}</caption>
            <thead className="border-b border-line text-xs text-fg-subtle">
              <tr>
                <th scope="col" className="w-40 px-4 py-3 font-medium">
                  {t("columns.field")}
                </th>
                <th scope="col" className="px-4 py-3 font-medium">
                  {sideLabel(from)}
                </th>
                <th scope="col" className="px-4 py-3 font-medium">
                  {sideLabel(to)}
                </th>
              </tr>
            </thead>
            <tbody>
              {fields.map((item) => (
                <tr
                  key={item.field}
                  className={cn("border-b border-line align-top last:border-b-0", item.changed && "bg-warning/10")}
                >
                  <th scope="row" className="px-4 py-3 font-medium text-fg">
                    {fieldLabel(item.field)}
                    {item.changed ? <span className="sr-only"> ({t("changed")})</span> : null}
                  </th>
                  <td className="whitespace-pre-wrap break-words px-4 py-3 text-fg-muted">
                    {show(item.field, item.before)}
                  </td>
                  <td className="whitespace-pre-wrap break-words px-4 py-3 text-fg">{show(item.field, item.after)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : null}

      {steps.length > 0 ? (
        <section aria-label={t("stepsCaption")} className="flex flex-col gap-2">
          <h3 className="text-sm font-semibold text-fg">{t("stepsCaption")}</h3>
          <ul className="flex flex-col gap-2">
            {steps.map((item, index) => (
              <li
                key={index}
                className={cn(
                  "grid gap-3 rounded-lg border border-line p-3 text-sm md:grid-cols-2",
                  kindStyles[item.kind],
                )}
              >
                <StepSide step={item.before} number={item.beforeNumber} label={sideLabel(from)} />
                <div>
                  <StepSide step={item.after} number={item.afterNumber} label={sideLabel(to)} />
                  <span className="sr-only">({t(`kinds.${item.kind}`)})</span>
                </div>
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      {links.length > 0 ? (
        <section aria-label={t("linksCaption")} className="flex flex-col gap-2">
          <h3 className="text-sm font-semibold text-fg">{t("linksCaption")}</h3>
          <ul className="flex flex-col gap-2">
            {links.map((item: LinkDiff, index) => (
              <li
                key={index}
                className={cn(
                  "grid gap-3 rounded-lg border border-line p-3 text-sm md:grid-cols-2",
                  kindStyles[item.kind],
                )}
              >
                <LinkSide link={item.before} />
                <div>
                  <LinkSide link={item.after} />
                  <span className="sr-only">({t(`kinds.${item.kind}`)})</span>
                </div>
              </li>
            ))}
          </ul>
        </section>
      ) : null}
    </div>
  );
}

function StepSide({ step, number, label }: { step: StepDiff["before"]; number: number | null; label: string }) {
  const t = useTranslations("testCases.steps");
  const tHistory = useTranslations("testCases.history");
  if (!step || number === null) {
    return <p className="text-fg-subtle">{tHistory("noStep", { version: label })}</p>;
  }
  return (
    <dl className="flex flex-col gap-1">
      <dt className="font-mono text-xs text-fg-subtle">
        {label} · {t("stepLabel", { number })}
      </dt>
      <dd className="whitespace-pre-wrap text-fg">{step.action}</dd>
      {step.test_data ? (
        <dd className="whitespace-pre-wrap text-fg-muted">
          <span className="text-fg-subtle">{t("testData")}: </span>
          {step.test_data}
        </dd>
      ) : null}
      {step.expected_result ? (
        <dd className="whitespace-pre-wrap text-fg-muted">
          <span className="text-fg-subtle">{t("expected")}: </span>
          {step.expected_result}
        </dd>
      ) : null}
    </dl>
  );
}

function LinkSide({ link }: { link: LinkDiff["before"] }) {
  const tKind = useTranslations("testCases.enums.linkKind");
  if (!link) {
    return <p className="text-fg-subtle">—</p>;
  }
  return (
    <p className="break-all">
      <span className="text-fg-subtle">{tKind(link.kind)}: </span>
      <span className="font-mono text-xs text-fg">{link.ref}</span>
      {link.title ? <span className="text-fg-muted"> · {link.title}</span> : null}
    </p>
  );
}
