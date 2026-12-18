"use client";

import { useId, useState, useTransition, type FormEvent } from "react";
import { CircleCheck, CircleX } from "lucide-react";
import { useTranslations } from "next-intl";

import { Alert } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { SelectField } from "@/components/ui/select-field";
import { TextField } from "@/components/ui/text-field";
import {
  testDataApi,
  type DataKind,
  type KindInfo,
  type ValidateBatchResult,
  type ValidationResult,
} from "@/lib/api/test-data";
import { cn } from "@/lib/cn";

import { CopyButton } from "./copy-button";
import { describeTestDataError, type TestDataErrorKey } from "./errors";
import { useLabels, type Labels } from "./use-labels";
import { parseBatchLines, type BatchLine, type FieldValue } from "./values";

type Mode = "single" | "batch";

interface ValidatePanelProps {
  kinds: readonly KindInfo[];
  maxBatch: number;
}

/** Checks pasted values: one at a time with details, or many at once as a table. */
export function ValidatePanel({ kinds, maxBatch }: ValidatePanelProps) {
  const t = useTranslations("testData.validate");
  const [mode, setMode] = useState<Mode>("single");
  const validatable = kinds.filter((info) => info.is_validatable);

  return (
    <section className="flex flex-col gap-6 rounded-xl border border-line bg-surface p-5 sm:p-6">
      <fieldset className="flex flex-col gap-2">
        <legend className="mb-2 text-xs font-semibold uppercase tracking-wider text-fg-subtle">{t("modes.label")}</legend>
        <div className="flex gap-1 self-start rounded-lg border border-line p-0.5">
          {(["single", "batch"] as const).map((option) => (
            <label
              key={option}
              className={cn(
                "relative rounded-md px-3 py-1.5 text-sm font-medium transition-colors has-[:focus-visible]:outline has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-accent",
                mode === option ? "bg-accent-soft text-fg" : "text-fg-muted hover:text-fg",
              )}
            >
              <input
                type="radio"
                name="validate-mode"
                value={option}
                checked={mode === option}
                onChange={() => setMode(option)}
                // Invisible but covering the label, so it takes the clicks.
                className="absolute inset-0 cursor-pointer appearance-none rounded-md opacity-0"
              />
              {t(`modes.${option}`)}
            </label>
          ))}
        </div>
      </fieldset>

      {mode === "single" ? (
        <SingleValidator kinds={validatable} />
      ) : (
        <BatchValidator kinds={validatable} maxBatch={maxBatch} />
      )}
    </section>
  );
}

function KindSelect({ kinds, value, onChange }: { kinds: readonly KindInfo[]; value: string; onChange: (value: string) => void }) {
  const t = useTranslations("testData.validate");
  const labels = useLabels();
  return (
    <SelectField
      name="kind"
      label={t("kind")}
      value={value}
      onChange={(event) => onChange(event.target.value)}
      options={[
        { value: "", label: t("autoDetect") },
        ...kinds.map((info) => ({ value: info.kind, label: labels.kind(info.kind) })),
      ]}
    />
  );
}

function SingleValidator({ kinds }: { kinds: readonly KindInfo[] }) {
  const t = useTranslations("testData");
  const [kind, setKind] = useState("");
  const [value, setValue] = useState("");
  const [inputError, setInputError] = useState(false);
  const [result, setResult] = useState<ValidationResult | null>(null);
  const [failure, setFailure] = useState<TestDataErrorKey | null>(null);
  const [pending, startTransition] = useTransition();

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (value.trim() === "") {
      setInputError(true);
      return;
    }
    setInputError(false);
    setFailure(null);
    startTransition(async () => {
      try {
        setResult(await testDataApi.validate({ value, ...(kind ? { kind: kind as DataKind } : {}) }));
      } catch (error) {
        setFailure(describeTestDataError(error));
      }
    });
  }

  return (
    <div className="flex flex-col gap-5">
      <form noValidate onSubmit={submit} className="grid gap-4 sm:grid-cols-[minmax(0,14rem)_minmax(0,1fr)_auto] sm:items-start">
        <KindSelect kinds={kinds} value={kind} onChange={setKind} />
        <TextField
          name="value"
          label={t("validate.value")}
          hint={t("validate.valueHint")}
          autoComplete="off"
          spellCheck={false}
          value={value}
          onChange={(event) => setValue(event.target.value)}
          error={inputError ? t("validate.emptyInput") : undefined}
          className="font-mono"
        />
        <Button type="submit" disabled={pending} className="sm:mt-7">
          {pending ? t("validate.submitting") : t("validate.submit")}
        </Button>
      </form>
      {failure ? <Alert tone="danger">{t(`errors.${failure}`)}</Alert> : null}
      {result ? <SingleResult result={result} /> : null}
    </div>
  );
}

function SingleResult({ result }: { result: ValidationResult }) {
  const t = useTranslations("testData");
  const labels = useLabels();
  const headingId = useId();
  const kindName = result.kind ? labels.kind(result.kind) : null;
  const heading = result.valid
    ? t("validate.validAs", { kind: kindName ?? "" })
    : kindName
      ? t("validate.invalidAs", { kind: kindName })
      : t("validate.unrecognized");
  const Icon = result.valid ? CircleCheck : CircleX;

  return (
    <section
      aria-labelledby={headingId}
      className={cn("rounded-xl border bg-canvas p-4", result.valid ? "border-success" : "border-danger")}
    >
      <h3 id={headingId} className="flex items-center gap-2 text-base font-semibold text-fg">
        <Icon aria-hidden className={cn("size-5", result.valid ? "text-success" : "text-danger")} />
        {heading}
      </h3>

      {result.error ? <p className="mt-2 text-sm text-fg">{labels.reason(result.error)}</p> : null}

      {result.valid ? (
        <dl className="mt-3 grid grid-cols-[minmax(0,11rem)_minmax(0,1fr)] gap-x-3 gap-y-1.5 text-sm">
          {result.formatted ? <CopyRow label={t("validate.masked")} value={result.formatted} /> : null}
          {result.value ? <CopyRow label={t("validate.unmasked")} value={result.value} /> : null}
          {result.details
            ? Object.entries(result.details).map(([key, value]) => (
                <div key={key} className="contents">
                  <dt className="text-fg-subtle">{labels.detail(key)}</dt>
                  <dd className="font-mono text-fg">{labels.value(value as FieldValue | string[])}</dd>
                </div>
              ))
            : null}
        </dl>
      ) : null}

      {result.also_valid_as.length > 0 ? (
        <p className="mt-3 text-xs text-fg-muted">
          {t("validate.alsoValidAs", { kinds: result.also_valid_as.map((kind) => labels.kind(kind)).join(", ") })}
        </p>
      ) : null}
    </section>
  );
}

function CopyRow({ label, value }: { label: string; value: string }) {
  const t = useTranslations("testData");
  return (
    <div className="contents">
      <dt className="text-fg-subtle">{label}</dt>
      <dd className="flex items-center gap-2 font-mono text-fg">
        {value}
        <CopyButton
          text={value}
          label={t("validate.copyValue", { value })}
          announcement={t("announce.copied", { value })}
          iconOnly
        />
      </dd>
    </div>
  );
}

function BatchValidator({ kinds, maxBatch }: { kinds: readonly KindInfo[]; maxBatch: number }) {
  const t = useTranslations("testData");
  const [kind, setKind] = useState("");
  const [text, setText] = useState("");
  const [inputError, setInputError] = useState<string | null>(null);
  const [outcome, setOutcome] = useState<{ lines: BatchLine[]; response: ValidateBatchResult } | null>(null);
  const [failure, setFailure] = useState<TestDataErrorKey | null>(null);
  const [pending, startTransition] = useTransition();
  const textareaId = useId();

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const lines = parseBatchLines(text);
    if (lines.length === 0) {
      setInputError(t("validate.emptyLines"));
      return;
    }
    if (lines.length > maxBatch) {
      setInputError(t("validate.tooManyLines", { max: maxBatch, count: lines.length }));
      return;
    }
    setInputError(null);
    setFailure(null);
    startTransition(async () => {
      try {
        const response = await testDataApi.validateBatch({
          values: lines.map((line) => line.value),
          ...(kind ? { kind: kind as DataKind } : {}),
        });
        setOutcome({ lines, response });
      } catch (error) {
        setFailure(describeTestDataError(error));
      }
    });
  }

  return (
    <div className="flex flex-col gap-5">
      <form noValidate onSubmit={submit} className="flex flex-col gap-4">
        <div className="max-w-xs">
          <KindSelect kinds={kinds} value={kind} onChange={setKind} />
        </div>
        <div className="flex flex-col gap-1.5">
          <label htmlFor={textareaId} className="text-sm font-medium text-fg">
            {t("validate.lines")}
          </label>
          <textarea
            id={textareaId}
            value={text}
            onChange={(event) => setText(event.target.value)}
            rows={8}
            spellCheck={false}
            aria-invalid={inputError ? true : undefined}
            aria-describedby={`${textareaId}-hint`}
            className={cn(
              "w-full rounded-lg border bg-canvas px-3 py-2.5 font-mono text-sm text-fg transition-colors",
              inputError ? "border-danger" : "border-line-strong hover:border-fg-subtle",
            )}
          />
          <p id={`${textareaId}-hint`} className={inputError ? "text-xs text-danger" : "text-xs text-fg-subtle"}>
            {inputError ?? t("validate.linesHint", { max: maxBatch })}
          </p>
        </div>
        <Button type="submit" disabled={pending} className="self-start">
          {pending ? t("validate.submitting") : t("validate.submit")}
        </Button>
      </form>
      {failure ? <Alert tone="danger">{t(`errors.${failure}`)}</Alert> : null}
      {outcome ? <BatchTable lines={outcome.lines} response={outcome.response} /> : null}
    </div>
  );
}

function resultDetail(result: ValidationResult, labels: Labels): string {
  if (result.error) {
    return labels.reason(result.error);
  }
  return result.formatted ?? "";
}

function BatchTable({ lines, response }: { lines: readonly BatchLine[]; response: ValidateBatchResult }) {
  const t = useTranslations("testData");
  const labels = useLabels();
  const captionId = useId();

  return (
    <div className="flex flex-col gap-3">
      <p className="text-sm font-medium text-fg">
        {t("validate.summary", { valid: response.valid_count, invalid: response.invalid_count })}
      </p>
      <div className="overflow-x-auto rounded-xl border border-line bg-canvas">
        <table aria-labelledby={captionId} className="w-full min-w-[36rem] text-left text-sm">
          <caption id={captionId} className="sr-only">
            {t("validate.table.label")}
          </caption>
          <thead className="border-b border-line text-xs text-fg-subtle">
            <tr>
              <th scope="col" className="px-3 py-2 font-medium">{t("validate.table.line")}</th>
              <th scope="col" className="px-3 py-2 font-medium">{t("validate.table.value")}</th>
              <th scope="col" className="px-3 py-2 font-medium">{t("validate.table.result")}</th>
              <th scope="col" className="px-3 py-2 font-medium">{t("validate.table.kind")}</th>
              <th scope="col" className="px-3 py-2 font-medium">{t("validate.table.detail")}</th>
            </tr>
          </thead>
          <tbody>
            {response.results.map((result, index) => (
              <tr key={index} className="border-b border-line last:border-b-0">
                <td className="px-3 py-1.5 font-mono text-xs text-fg-subtle">{lines[index]?.line ?? index + 1}</td>
                <th scope="row" className="max-w-56 truncate px-3 py-1.5 font-mono text-xs font-normal text-fg">
                  {result.input}
                </th>
                <td className="px-3 py-1.5">
                  <span
                    className={cn(
                      "inline-flex items-center gap-1 text-xs font-semibold",
                      result.valid ? "text-success" : "text-danger",
                    )}
                  >
                    {result.valid ? <CircleCheck aria-hidden className="size-3.5" /> : <CircleX aria-hidden className="size-3.5" />}
                    {result.valid ? t("validate.valid") : t("validate.invalid")}
                  </span>
                </td>
                <td className="px-3 py-1.5 text-xs text-fg-muted">{result.kind ? labels.kind(result.kind) : "—"}</td>
                <td className="px-3 py-1.5 text-xs text-fg-muted">{resultDetail(result, labels)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}
