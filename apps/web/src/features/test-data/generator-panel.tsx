"use client";

import { useId, useRef, useState, useTransition, type FormEvent, type KeyboardEvent } from "react";
import { Sparkles } from "lucide-react";
import { useTranslations } from "next-intl";

import { Alert } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { TextField } from "@/components/ui/text-field";
import { testDataApi, type GenerateInput, type GenerateResult, type KindInfo, type OptionName } from "@/lib/api/test-data";

import { useAnnounce } from "./announcer";
import { CopyButton } from "./copy-button";
import { describeTestDataError, type TestDataErrorKey } from "./errors";
import { ExportBar } from "./export-bar";
import { OptionFields } from "./option-fields";
import { toGenerateInput, validateForm, type FormErrors, type FormField, type GeneratorForm } from "./options-form";
import { ResultsView } from "./results-view";
import { useLabels } from "./use-labels";
import { batchClipboardText } from "./values";

/** A batch on screen and the request that produced it. */
export interface GeneratedBatch {
  input: GenerateInput;
  result: GenerateResult;
}

interface GeneratorPanelProps {
  kind: KindInfo;
  maxBatch: number;
  form: GeneratorForm;
  onFormChange: (form: GeneratorForm) => void;
  batch: GeneratedBatch | undefined;
  onGenerated: (batch: GeneratedBatch) => void;
}

const FIELD_ORDER: readonly FormField[] = ["min_age", "max_age", "count", "seed"];

/** Options, count and seed for one generator, its last batch and the export buttons. */
export function GeneratorPanel({ kind, maxBatch, form, onFormChange, batch, onGenerated }: GeneratorPanelProps) {
  const t = useTranslations("testData");
  const labels = useLabels();
  const announce = useAnnounce();
  const formRef = useRef<HTMLFormElement>(null);
  const headingId = useId();
  const [errors, setErrors] = useState<FormErrors>({});
  const [failure, setFailure] = useState<TestDataErrorKey | null>(null);
  const [pending, startTransition] = useTransition();

  function errorText(field: FormField): string | undefined {
    const error = errors[field];
    switch (error) {
      case undefined:
        return undefined;
      case "countRange":
        return t("generate.validation.countRange", { max: maxBatch });
      default:
        return t(`generate.validation.${error}`);
    }
  }

  function setOption(name: OptionName, value: string | boolean) {
    onFormChange({ ...form, options: { ...form.options, [name]: value } });
  }

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const found = validateForm(kind, form, maxBatch);
    setErrors(found);
    const firstInvalid = FIELD_ORDER.find((field) => found[field]);
    if (firstInvalid) {
      formRef.current?.querySelector<HTMLInputElement>(`[name="${firstInvalid}"]`)?.focus();
      return;
    }

    const input = toGenerateInput(kind, form);
    setFailure(null);
    startTransition(async () => {
      try {
        const result = await testDataApi.generate(input);
        onGenerated({ input, result });
        // The results are on screen already; only screen readers need telling.
        announce(t("announce.generated", { count: result.items.length }), { visual: false });
      } catch (error) {
        setFailure(describeTestDataError(error));
      }
    });
  }

  // Enter generates from any control, including selects and checkboxes,
  // which do not submit a form on their own.
  function onKeyDown(event: KeyboardEvent<HTMLFormElement>) {
    const target = event.target as HTMLElement;
    if (event.key === "Enter" && !event.nativeEvent.isComposing && (target.tagName === "SELECT" || target.getAttribute("type") === "checkbox")) {
      event.preventDefault();
      formRef.current?.requestSubmit();
    }
  }

  const result = batch?.result;

  return (
    <section aria-labelledby={headingId} className="flex min-w-0 flex-col gap-6 rounded-xl border border-line bg-surface p-5 sm:p-6">
      <header>
        <h2 id={headingId} className="text-lg font-semibold text-fg">
          {labels.kind(kind.kind)}
        </h2>
        <p className="mt-1 text-sm text-fg-muted">{labels.kindHint(kind.kind)}</p>
      </header>

      <form ref={formRef} noValidate onSubmit={submit} onKeyDown={onKeyDown} className="flex flex-col gap-5">
        <fieldset className="flex flex-col gap-3">
          <legend className="mb-3 text-xs font-semibold uppercase tracking-wider text-fg-subtle">
            {t("options.title")}
          </legend>
          <OptionFields
            kind={kind}
            form={form}
            onChange={setOption}
            errorFor={(name) => (name === "min_age" || name === "max_age" ? errorText(name) : undefined)}
          />
        </fieldset>

        <div className="grid gap-4 sm:grid-cols-[minmax(0,8rem)_minmax(0,1fr)_auto] sm:items-start">
          <TextField
            name="count"
            label={t("generate.count")}
            hint={t("generate.countHint", { max: maxBatch })}
            inputMode="numeric"
            autoComplete="off"
            value={form.count}
            onChange={(event) => onFormChange({ ...form, count: event.target.value })}
            error={errorText("count")}
          />
          <TextField
            name="seed"
            label={t("generate.seed")}
            hint={t("generate.seedHint")}
            inputMode="numeric"
            autoComplete="off"
            value={form.seed}
            onChange={(event) => onFormChange({ ...form, seed: event.target.value })}
            error={errorText("seed")}
          />
          <div className="flex flex-col gap-1.5 sm:mt-7">
            <Button type="submit" disabled={pending} aria-keyshortcuts="Enter">
              <Sparkles aria-hidden className="size-4" />
              {pending ? t("generate.submitting") : t("generate.submit")}
            </Button>
            <p className="text-xs text-fg-subtle sm:max-w-40">{t("generate.shortcut")}</p>
          </div>
        </div>
        {failure ? <Alert tone="danger">{t(`errors.${failure}`)}</Alert> : null}
      </form>

      <section aria-labelledby={`${headingId}-results`} aria-busy={pending} className="flex flex-col gap-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h3 id={`${headingId}-results`} className="text-sm font-semibold text-fg">
            {t("results.title")}
            {result ? (
              <span className="ml-2 font-mono text-xs font-normal text-fg-subtle">
                {t("results.count", { count: result.items.length })}
              </span>
            ) : null}
          </h3>
          {result ? (
            <CopyButton
              text={batchClipboardText(result.items)}
              label={t("results.copyAll")}
              announcement={t("announce.copiedAll", { count: result.items.length })}
              className="border border-line-strong"
            >
              {t("results.copyAll")}
            </CopyButton>
          ) : null}
        </div>

        {result ? (
          <>
            <SeedBar seed={result.seed} onReuse={() => onFormChange({ ...form, seed: String(result.seed) })} />
            <ResultsView kind={kind} items={result.items} />
            <ExportBar key={`${kind.kind}-${result.seed}`} input={batch.input} result={result} />
          </>
        ) : (
          <p className="rounded-xl border border-dashed border-line px-4 py-6 text-sm text-fg-muted">{t("results.empty")}</p>
        )}
      </section>
    </section>
  );
}

function SeedBar({ seed, onReuse }: { seed: number; onReuse: () => void }) {
  const t = useTranslations("testData");
  const text = String(seed);
  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-1 rounded-lg border border-line bg-canvas px-3 py-1.5">
      <span className="text-xs font-medium text-fg-muted">{t("results.seed")}</span>
      <code className="font-mono text-sm text-fg">{text}</code>
      <CopyButton text={text} label={t("results.copySeed")} announcement={t("announce.copiedSeed", { seed: text })} iconOnly />
      <Button variant="ghost" size="sm" onClick={onReuse}>
        {t("results.useSeed")}
      </Button>
      <p className="min-w-0 flex-1 text-xs text-fg-subtle">{t("results.reproduce")}</p>
    </div>
  );
}
