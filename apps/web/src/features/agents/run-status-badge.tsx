import { useTranslations } from "next-intl";

import { Badge, type BadgeTone } from "@/components/ui/badge";
import type { AgentRunStatus } from "@/lib/api";

const tones: Record<AgentRunStatus, BadgeTone> = {
  queued: "muted",
  running: "accent",
  succeeded: "success",
  failed: "danger",
  cancelled: "warning",
};

export function RunStatusBadge({ status }: { status: AgentRunStatus }) {
  const t = useTranslations("agents.status");
  return <Badge tone={tones[status]}>{t(status)}</Badge>;
}
