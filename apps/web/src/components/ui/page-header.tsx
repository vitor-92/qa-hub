interface PageHeaderProps {
  title: string;
  description: string;
  /** Short status shown next to the title, such as "In development". */
  badge?: string;
}

export function PageHeader({ title, description, badge }: PageHeaderProps) {
  return (
    <header className="mb-8">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <h1 className="text-2xl font-semibold tracking-tight text-fg sm:text-3xl">{title}</h1>
        {badge ? (
          <span className="rounded-full border border-line-strong px-2.5 py-0.5 text-xs font-medium text-fg-muted">
            {badge}
          </span>
        ) : null}
      </div>
      <p className="mt-2 max-w-2xl text-sm text-fg-muted sm:text-base">{description}</p>
    </header>
  );
}
