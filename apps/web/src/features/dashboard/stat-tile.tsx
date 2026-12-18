interface StatTileProps {
  label: string;
  /** Formatted value, or `null` while there is nothing to measure. */
  value: string | null;
  /** Shown in place of a value that does not exist yet. */
  emptyLabel: string;
}

export function StatTile({ label, value, emptyLabel }: StatTileProps) {
  return (
    <div className="rounded-xl border border-line bg-surface p-5">
      <dt className="text-sm text-fg-muted">{label}</dt>
      <dd className="mt-3">
        {value === null ? (
          <>
            <span aria-hidden className="block font-mono text-3xl font-semibold text-fg-subtle">
              –
            </span>
            <span className="mt-1 block text-xs text-fg-subtle">{emptyLabel}</span>
          </>
        ) : (
          <span className="block font-mono text-3xl font-semibold tabular-nums text-fg">{value}</span>
        )}
      </dd>
    </div>
  );
}
