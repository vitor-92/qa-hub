import { useTranslations } from "next-intl";

import { Badge, type BadgeTone } from "@/components/ui/badge";
import type { Priority, Status } from "@/lib/api";

const priorityTones: Record<Priority, BadgeTone> = {
  critical: "danger",
  high: "warning",
  medium: "accent",
  low: "muted",
};

const statusTones: Record<Status, BadgeTone> = {
  draft: "neutral",
  ready: "success",
  deprecated: "muted",
};

export function PriorityBadge({ priority }: { priority: Priority }) {
  const t = useTranslations("testCases.enums.priority");
  return <Badge tone={priorityTones[priority]}>{t(priority)}</Badge>;
}

export function StatusBadge({ status }: { status: Status }) {
  const t = useTranslations("testCases.enums.status");
  return <Badge tone={statusTones[status]}>{t(status)}</Badge>;
}
