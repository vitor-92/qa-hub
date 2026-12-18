import { getTranslations } from "next-intl/server";

/** Stands in for a workspace page when there is no workspace to show. */
export async function WorkspaceUnavailable({ status }: { status: "none" | "unavailable" }) {
  const t = await getTranslations("settings");
  return <p className="text-sm text-fg-muted">{status === "none" ? t("noWorkspace") : t("unavailable")}</p>;
}
