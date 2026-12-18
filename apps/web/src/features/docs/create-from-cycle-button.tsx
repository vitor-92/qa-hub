"use client";

import { useState } from "react";
import { useRouter } from "next/navigation";
import { FilePlus2 } from "lucide-react";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { documentsApi } from "@/lib/api/documents";

import { ActionFeedback, type Feedback } from "../settings/action-feedback";
import { failure } from "../test-cycles/feedback";

import { documentHref } from "./docs";

/** Saves a cycle's report as a release test report in Docs and opens it. */
export function CreateFromCycleButton({
  workspaceId,
  projectId,
  cycleId,
}: {
  workspaceId: string;
  projectId: string;
  cycleId: string;
}) {
  const t = useTranslations("docs.fromCycle");
  const router = useRouter();
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<Feedback>(null);

  return (
    <>
      <Button
        variant="secondary"
        className="py-2"
        disabled={busy}
        onClick={async () => {
          setBusy(true);
          setFeedback(null);
          try {
            const document = await documentsApi(workspaceId).fromCycleReport(projectId, cycleId);
            router.push(documentHref(document.id));
          } catch (error) {
            setFeedback(failure(error));
            setBusy(false);
          }
        }}
      >
        <FilePlus2 aria-hidden className="size-4" />
        {busy ? t("creating") : t("action")}
      </Button>
      <ActionFeedback feedback={feedback} className="basis-full" />
    </>
  );
}
