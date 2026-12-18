import { Sparkles } from "lucide-react";
import { useTranslations } from "next-intl";

import { Badge } from "@/components/ui/badge";

/** Marks a test case drafted by an AI run. Renders nothing for other sources. */
export function AiBadge({ source }: { source: string | null | undefined }) {
  const t = useTranslations("agents.aiBadge");
  if (source !== "ai") {
    return null;
  }
  return (
    <Badge tone="accent" title={t("title")} className="gap-1">
      <Sparkles aria-hidden className="size-3" />
      <span data-testid="ai-badge">{t("label")}</span>
      <span className="sr-only">{t("title")}</span>
    </Badge>
  );
}
