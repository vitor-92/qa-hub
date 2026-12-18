import { useTranslations } from "next-intl";

import { Badge, type BadgeTone } from "@/components/ui/badge";
import type { CycleStatus, ExecutionStatus } from "@/lib/api";

const executionTones: Record<ExecutionStatus, BadgeTone> = {
  passed: "success",
  failed: "danger",
  blocked: "warning",
  skipped: "muted",
  in_progress: "accent",
  not_run: "neutral",
};

const cycleTones: Record<CycleStatus, BadgeTone> = {
  planned: "neutral",
  in_progress: "accent",
  done: "success",
};

export function ExecutionStatusBadge({ status }: { status: ExecutionStatus }) {
  const t = useTranslations("testCycles.enums.executionStatus");
  return <Badge tone={executionTones[status]}>{t(status)}</Badge>;
}

export function CycleStatusBadge({ status }: { status: CycleStatus }) {
  const t = useTranslations("testCycles.enums.cycleStatus");
  return <Badge tone={cycleTones[status]}>{t(status)}</Badge>;
}
