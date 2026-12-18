import type { Metadata } from "next";
import type { Messages } from "next-intl";
import { CircleDashed } from "lucide-react";
import { getMessages } from "next-intl/server";

import { EmptyState } from "@/components/ui/empty-state";
import { PageHeader } from "@/components/ui/page-header";
import { navItems } from "@/config/navigation";

type ModuleMessages = Messages["modules"];

/** Modules are the entries under `modules` in the message catalog that describe a product area. */
export type ModuleId = {
  [Key in keyof ModuleMessages]: ModuleMessages[Key] extends { capabilities: string[] } ? Key : never;
}[keyof ModuleMessages];

export async function moduleMetadata(moduleId: ModuleId): Promise<Metadata> {
  const messages = await getMessages();
  const copy = messages.modules[moduleId];

  return { title: copy.title, description: copy.description };
}

function moduleIcon(moduleId: ModuleId) {
  const item = navItems.find((candidate) => candidate.id === moduleId);
  return item?.icon ?? CircleDashed;
}

/**
 * Landing page of a module that has no features yet: what it is for, and what
 * is planned for it. Each module replaces this with its real screens.
 */
export async function ModulePage({ moduleId }: { moduleId: ModuleId }) {
  const messages = await getMessages();
  const copy = messages.modules[moduleId];

  return (
    <>
      <PageHeader title={copy.title} description={copy.description} badge={messages.modules.statusBadge} />
      <div className="grid gap-8 rounded-xl border border-dashed border-line-strong p-6 sm:p-8 lg:grid-cols-[minmax(0,1fr)_minmax(0,1fr)] lg:gap-12">
        <EmptyState icon={moduleIcon(moduleId)} title={copy.emptyTitle} body={copy.emptyBody} />
        <section>
          <h2 className="text-xs font-semibold uppercase tracking-wider text-fg-subtle">
            {messages.modules.plannedTitle}
          </h2>
          <ul className="mt-4 flex flex-col gap-3">
            {copy.capabilities.map((capability) => (
              <li key={capability} className="flex gap-3 text-sm leading-relaxed text-fg-muted">
                <CircleDashed aria-hidden className="mt-0.5 size-4 shrink-0 text-fg-subtle" />
                <span>{capability}</span>
              </li>
            ))}
          </ul>
        </section>
      </div>
    </>
  );
}
