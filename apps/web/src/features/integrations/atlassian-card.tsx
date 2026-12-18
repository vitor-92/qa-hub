"use client";

import { useState, type FormEvent } from "react";
import { ExternalLink, KeyRound, PlugZap, Unplug } from "lucide-react";
import { useFormatter, useTranslations } from "next-intl";

import { Alert } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Dialog } from "@/components/ui/dialog";
import { TextField } from "@/components/ui/text-field";
import type { AtlassianConnection, IntegrationsApi } from "@/lib/api/integrations";

import { ActionFeedback, type Feedback } from "../settings/action-feedback";
import { failure } from "../test-cycles/feedback";

import { normalizeSiteUrl } from "./jira-status";

/** Atlassian's page for creating API tokens. */
export const ATLASSIAN_TOKEN_URL = "https://id.atlassian.com/manage-profile/security/api-tokens";

interface AtlassianCardProps {
  api: IntegrationsApi;
  connection: AtlassianConnection | null;
  canManage: boolean;
  onChange: (connection: AtlassianConnection | null) => void;
}

function fieldValue(data: FormData, name: string): string {
  return String(data.get(name) ?? "").trim();
}

/** Connect, test, change and disconnect the workspace's Atlassian site. */
export function AtlassianCard({ api, connection, canManage, onChange }: AtlassianCardProps) {
  const t = useTranslations("integrations.atlassian");
  const format = useFormatter();
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<Feedback>(null);
  const [editing, setEditing] = useState(false);
  const [confirming, setConfirming] = useState(false);

  async function run(action: () => Promise<Feedback>) {
    setBusy(true);
    setFeedback(null);
    try {
      setFeedback(await action());
      return true;
    } catch (error) {
      setFeedback(failure(error));
      return false;
    } finally {
      setBusy(false);
    }
  }

  async function connect(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const data = new FormData(event.currentTarget);
    const site = fieldValue(data, "base_url");
    await run(async () => {
      const created = await api.connect({
        base_url: normalizeSiteUrl(site) ?? site,
        email: fieldValue(data, "email"),
        api_token: fieldValue(data, "api_token"),
      });
      onChange(created);
      return { tone: "success", message: t("connected", { site: created.base_url, name: created.account_name }) };
    });
  }

  async function update(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const data = new FormData(event.currentTarget);
    const token = fieldValue(data, "api_token");
    const ok = await run(async () => {
      const updated = await api.update({ email: fieldValue(data, "email"), api_token: token || null });
      onChange(updated);
      return { tone: "success", message: t("saved") };
    });
    if (ok) {
      setEditing(false);
    }
  }

  const tokenLink = (
    <a
      href={ATLASSIAN_TOKEN_URL}
      target="_blank"
      rel="noreferrer noopener"
      className="inline-flex items-center gap-1 text-xs text-accent hover:underline"
    >
      {t("createToken")}
      <ExternalLink aria-hidden className="size-3" />
    </a>
  );

  return (
    <Card title={t("title")} description={t("description")}>
      {connection ? (
        <div className="flex flex-col gap-4">
          <dl className="grid gap-x-6 gap-y-3 text-sm sm:grid-cols-[max-content_minmax(0,1fr)]">
            <dt className="text-fg-subtle">{t("status")}</dt>
            <dd>
              {connection.status === "connected" ? (
                <Badge tone="success">{t("statusConnected")}</Badge>
              ) : (
                <Badge tone="danger">{t("statusFailing")}</Badge>
              )}
            </dd>
            <dt className="text-fg-subtle">{t("site")}</dt>
            <dd className="break-all font-mono text-fg">{connection.base_url}</dd>
            <dt className="text-fg-subtle">{t("account")}</dt>
            <dd className="text-fg">
              {connection.account_name} <span className="text-fg-muted">· {connection.account_email}</span>
            </dd>
            <dt className="text-fg-subtle">{t("token")}</dt>
            <dd className="font-mono text-fg" data-testid="token-hint">
              {connection.token_hint || "••••"}
            </dd>
            <dt className="text-fg-subtle">{t("lastChecked")}</dt>
            <dd className="text-fg">
              {connection.last_checked_at
                ? format.dateTime(new Date(connection.last_checked_at), { dateStyle: "medium", timeStyle: "short" })
                : t("never")}
              {connection.connected_by ? (
                <span className="text-fg-muted"> · {t("connectedBy", { name: connection.connected_by.name })}</span>
              ) : null}
            </dd>
          </dl>
          {connection.status === "failing" && connection.last_check_error ? (
            <Alert tone="danger">{connection.last_check_error}</Alert>
          ) : null}
          {canManage ? (
            <div className="flex flex-wrap gap-2">
              <Button
                variant="secondary"
                disabled={busy}
                onClick={() =>
                  void run(async () => {
                    const checked = await api.test();
                    onChange(checked);
                    return checked.status === "connected"
                      ? { tone: "success", message: t("testOk") }
                      : { tone: "danger", error: { kind: "server", message: t("testFailed") } };
                  })
                }
              >
                <PlugZap aria-hidden className="size-4" />
                {busy ? t("testing") : t("test")}
              </Button>
              <Button variant="secondary" disabled={busy} onClick={() => setEditing(true)}>
                <KeyRound aria-hidden className="size-4" />
                {t("edit")}
              </Button>
              <Button variant="danger" disabled={busy} onClick={() => setConfirming(true)}>
                <Unplug aria-hidden className="size-4" />
                {t("disconnect")}
              </Button>
            </div>
          ) : null}
        </div>
      ) : canManage ? (
        <form onSubmit={connect} className="flex max-w-xl flex-col gap-4" aria-label={t("title")}>
          <p className="text-sm text-fg-muted">{t("notConnected")}</p>
          <TextField
            name="base_url"
            label={t("siteUrl")}
            hint={t("siteUrlHint")}
            placeholder="https://your-team.atlassian.net"
            required
            autoComplete="url"
          />
          <TextField name="email" type="email" label={t("email")} hint={t("emailHint")} required autoComplete="email" />
          <div className="flex flex-col gap-1.5">
            <TextField
              name="api_token"
              type="password"
              label={t("apiToken")}
              hint={t("apiTokenHint")}
              required
              autoComplete="off"
            />
            {tokenLink}
          </div>
          <Button type="submit" disabled={busy} className="self-start">
            {busy ? t("connecting") : t("connect")}
          </Button>
        </form>
      ) : (
        <p className="text-sm text-fg-muted">
          {t("notConnected")} {t("askAdmin")}
        </p>
      )}

      <ActionFeedback feedback={feedback} className="mt-4" />

      {connection ? (
        <>
          <Dialog
            open={editing}
            onClose={() => setEditing(false)}
            title={t("editTitle")}
            description={t("editDescription")}
          >
            <form onSubmit={update} className="flex flex-col gap-4">
              <TextField name="email" type="email" label={t("email")} defaultValue={connection.account_email} required />
              <div className="flex flex-col gap-1.5">
                <TextField
                  name="api_token"
                  type="password"
                  label={t("apiToken")}
                  hint={t("apiTokenKeep")}
                  autoComplete="off"
                />
                {tokenLink}
              </div>
              <div className="flex justify-end gap-2">
                <Button variant="secondary" onClick={() => setEditing(false)} disabled={busy}>
                  {t("cancel")}
                </Button>
                <Button type="submit" disabled={busy}>
                  {t("save")}
                </Button>
              </div>
            </form>
          </Dialog>
          <Dialog
            open={confirming}
            onClose={() => setConfirming(false)}
            title={t("disconnectTitle")}
            description={t("disconnectBody", { site: connection.base_url })}
          >
            <div className="flex justify-end gap-2">
              <Button variant="secondary" onClick={() => setConfirming(false)} disabled={busy}>
                {t("cancel")}
              </Button>
              <Button
                variant="danger"
                disabled={busy}
                onClick={async () => {
                  const ok = await run(async () => {
                    await api.disconnect();
                    onChange(null);
                    return { tone: "success", message: t("disconnected") };
                  });
                  if (ok) {
                    setConfirming(false);
                  }
                }}
              >
                {t("disconnect")}
              </Button>
            </div>
          </Dialog>
        </>
      ) : null}
    </Card>
  );
}
