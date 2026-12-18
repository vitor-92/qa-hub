interface DetailListProps {
  items: readonly { label: string; value: string }[];
}

/** Read-only label and value pairs. */
export function DetailList({ items }: DetailListProps) {
  return (
    <dl className="grid gap-x-8 gap-y-4 sm:grid-cols-2">
      {items.map((item) => (
        <div key={item.label} className="min-w-0">
          <dt className="text-xs font-medium text-fg-subtle">{item.label}</dt>
          <dd className="mt-1 truncate text-sm text-fg">{item.value}</dd>
        </div>
      ))}
    </dl>
  );
}
