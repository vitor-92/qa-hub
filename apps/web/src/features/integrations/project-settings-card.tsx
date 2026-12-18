"use client";

import { useEffect, useState, type FormEvent } from "react";
import { Settings2 } from "lucide-react";
import { useTranslations } from "next-intl";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Dialog } from "@/components/ui/dialog";
import { SelectField } from "@/components/ui/select-field";
import { TextField } from "@/components/ui/text-field";
import type {
  ConfluenceSpace,
  IntegrationsApi,
  JiraIssueType,
  JiraProject,
  ProjectIntegrationSettings,
} from "@/lib/api/integrations";

import { ActionFeedback, type Feedback } from "../settings/action-feedback";
import { failure } from "../test-cycles/feedback";

interface ProjectSettingsCardProps {
  api: IntegrationsApi;
  projects: ProjectIntegrationSettings[];
  connected: boolean;
  canManage: boolean;
  onSaved: (settings: ProjectIntegrationSettings) => void;
}

/** Where each QA Hub project files bugs, pushes cases and publishes documents. */
export function ProjectSettingsCard({ api, projects, connected, canManage, onSaved }: ProjectSettingsCardProps) {
  const t = useTranslations("integrations.projects");
  const [editing, setEditing] = useState<ProjectIntegrationSettings | null>(null);
  const [notice, setNotice] = useState<Feedback>(null);

  return (
    <Card title={t("title")} description={t("description")}>
      {!connected ? <p className="mb-4 text-sm text-fg-muted">{t("connectFirst")}</p> : null}
      {projects.length === 0 ? (
        <p className="text-sm text-fg-subtle">{t("none")}</p>
      ) : (
        <div className="overflow-x-auto">
          <table className="w-full min-w-[40rem] text-left text-sm">
            <thead className="border-b border-line text-xs text-fg-subtle">
              <tr>
                <th scope="col" className="py-2 pr-4 font-medium">
                  {t("project")}
                </th>
                <th scope="col" className="py-2 pr-4 font-medium">
                  {t("jira")}
                </th>
                <th scope="col" className="py-2 pr-4 font-medium">
                  {t("confluence")}
                </th>
                <th scope="col" className="py-2 pr-4 font-medium">
                  {t("ready")}
                </th>
                {canManage ? <th scope="col" className="sr-only">{t("configure")}</th> : null}
              </tr>
            </thead>
            <tbody className="divide-y divide-line">
              {projects.map((project) => (
                <tr key={project.project_id} data-project={project.project_key}>
                  <th scope="row" className="py-3 pr-4 font-normal">
                    <span className="font-mono text-xs font-semibold text-accent">{project.project_key}</span>{" "}
                    <span className="text-fg">{project.project_name}</span>
                  </th>
                  <td className="py-3 pr-4 text-fg-muted">
                    {project.jira_project_key ? (
                      <>
                        <span className="font-mono text-fg">{project.jira_project_key}</span>
                        {project.jira_bug_issue_type ? ` · ${project.jira_bug_issue_type.name}` : ""}
                        {project.jira_test_issue_type ? ` / ${project.jira_test_issue_type.name}` : ""}
                      </>
                    ) : (
                      <span className="text-fg-subtle">{t("notSet")}</span>
                    )}
                  </td>
                  <td className="py-3 pr-4 text-fg-muted">
                    {project.confluence_space ? (
                      <>
                        <span className="font-mono text-fg">{project.confluence_space.key}</span>
                        {project.confluence_parent_page_id ? ` · #${project.confluence_parent_page_id}` : ""}
                      </>
                    ) : (
                      <span className="text-fg-subtle">{t("notSet")}</span>
                    )}
                  </td>
                  <td className="py-3 pr-4">
                    <div className="flex flex-wrap gap-1">
                      <Badge tone={project.jira_bugs_ready ? "success" : "muted"}>{t("bugs")}</Badge>
                      <Badge tone={project.jira_tests_ready ? "success" : "muted"}>{t("cases")}</Badge>
                      <Badge tone={project.confluence_ready ? "success" : "muted"}>{t("docs")}</Badge>
                    </div>
                  </td>
                  {canManage ? (
                    <td className="py-3 text-right">
                      <Button
                        size="sm"
                        variant="secondary"
                        disabled={!connected}
                        onClick={() => {
                          setNotice(null);
                          setEditing(project);
                        }}
                        aria-label={`${t("configure")} ${project.project_key}`}
                      >
                        <Settings2 aria-hidden className="size-3.5" />
                        {t("configure")}
                      </Button>
                    </td>
                  ) : null}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      <ActionFeedback feedback={notice} className="mt-4" />
      {editing ? (
        <ConfigureDialog
          key={editing.project_id}
          api={api}
          project={editing}
          onClose={() => setEditing(null)}
          onSaved={(saved) => {
            onSaved(saved);
            setEditing(null);
            setNotice({ tone: "success", message: t("saved", { project: saved.project_key }) });
          }}
        />
      ) : null}
    </Card>
  );
}

interface Catalog {
  projects: JiraProject[];
  spaces: ConfluenceSpace[];
}

function ConfigureDialog({
  api,
  project,
  onClose,
  onSaved,
}: {
  api: IntegrationsApi;
  project: ProjectIntegrationSettings;
  onClose: () => void;
  onSaved: (settings: ProjectIntegrationSettings) => void;
}) {
  const t = useTranslations("integrations.projects");
  const tCommon = useTranslations("integrations.atlassian");
  const [catalog, setCatalog] = useState<Catalog | null>(null);
  const [jiraKey, setJiraKey] = useState(project.jira_project_key ?? "");
  const [issueTypes, setIssueTypes] = useState<{ key: string; types: JiraIssueType[] } | null>(null);
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<Feedback>(null);

  useEffect(() => {
    let cancelled = false;
    Promise.all([api.jiraProjects(), api.confluenceSpaces()])
      .then(([projects, spaces]) => {
        if (!cancelled) {
          setCatalog({ projects, spaces });
        }
      })
      .catch((error: unknown) => {
        if (!cancelled) {
          setFeedback(failure(error));
        }
      });
    return () => {
      cancelled = true;
    };
  }, [api]);

  useEffect(() => {
    if (!jiraKey) {
      return;
    }
    let cancelled = false;
    api
      .issueTypes(jiraKey)
      .then((types) => {
        if (!cancelled) {
          setIssueTypes({ key: jiraKey, types });
        }
      })
      .catch((error: unknown) => {
        if (!cancelled) {
          setFeedback(failure(error));
        }
      });
    return () => {
      cancelled = true;
    };
  }, [api, jiraKey]);

  const types = issueTypes?.key === jiraKey ? issueTypes.types : [];
  const typeOptions = [
    { value: "", label: t("noneOption") },
    ...types.map((type) => ({ value: type.id, label: type.name })),
  ];
  const pickType = (current: { id: string } | null | undefined, fallbackName: string) => {
    if (current && types.some((type) => type.id === current.id)) {
      return current.id;
    }
    return types.find((type) => type.name.toLowerCase() === fallbackName)?.id ?? "";
  };

  async function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const data = new FormData(event.currentTarget);
    const typeRef = (name: string) => {
      const id = String(data.get(name) ?? "");
      const type = types.find((candidate) => candidate.id === id);
      return type ? { id: type.id, name: type.name } : null;
    };
    const spaceId = String(data.get("space") ?? "");
    const space = catalog?.spaces.find((candidate) => candidate.id === spaceId);
    const parent = String(data.get("parent") ?? "").trim();
    setBusy(true);
    setFeedback(null);
    try {
      onSaved(
        await api.saveProjectSettings(project.project_id, {
          jira_project_key: jiraKey || null,
          jira_bug_issue_type: jiraKey ? typeRef("bug_type") : null,
          jira_test_issue_type: jiraKey ? typeRef("test_type") : null,
          confluence_space: space ? { id: space.id, key: space.key } : null,
          confluence_parent_page_id: space && parent ? parent : null,
        }),
      );
    } catch (error) {
      setFeedback(failure(error));
    } finally {
      setBusy(false);
    }
  }

  const loadingTypes = Boolean(jiraKey) && issueTypes?.key !== jiraKey;

  return (
    <Dialog
      open
      onClose={onClose}
      title={t("configureTitle", { project: project.project_key })}
      description={t("configureDescription")}
    >
      {catalog ? (
        <form onSubmit={save} className="flex flex-col gap-4">
          <SelectField
            name="jira_project"
            label={t("jiraProject")}
            value={jiraKey}
            onChange={(event) => setJiraKey(event.target.value)}
            options={[
              { value: "", label: t("noneOption") },
              ...catalog.projects.map((candidate) => ({
                value: candidate.key,
                label: `${candidate.key} – ${candidate.name}`,
              })),
            ]}
          />
          {jiraKey ? (
            loadingTypes ? (
              <p className="text-sm text-fg-muted">{t("loading")}</p>
            ) : (
              <div className="grid gap-4 sm:grid-cols-2">
                <SelectField
                  key={`bug-${jiraKey}`}
                  name="bug_type"
                  label={t("bugType")}
                  defaultValue={pickType(project.jira_bug_issue_type, "bug")}
                  options={typeOptions}
                />
                <SelectField
                  key={`test-${jiraKey}`}
                  name="test_type"
                  label={t("testType")}
                  defaultValue={pickType(project.jira_test_issue_type, "test")}
                  options={typeOptions}
                />
              </div>
            )
          ) : null}
          <SelectField
            name="space"
            label={t("space")}
            defaultValue={project.confluence_space?.id ?? ""}
            options={[
              { value: "", label: t("noneOption") },
              ...catalog.spaces.map((space) => ({ value: space.id, label: `${space.key} – ${space.name}` })),
            ]}
          />
          <TextField
            name="parent"
            label={t("parentPage")}
            hint={t("parentPageHint")}
            inputMode="numeric"
            pattern="[0-9]*"
            defaultValue={project.confluence_parent_page_id ?? ""}
          />
          <ActionFeedback feedback={feedback} />
          <div className="flex justify-end gap-2">
            <Button variant="secondary" onClick={onClose} disabled={busy}>
              {tCommon("cancel")}
            </Button>
            <Button type="submit" disabled={busy || loadingTypes}>
              {tCommon("save")}
            </Button>
          </div>
        </form>
      ) : (
        <div className="flex flex-col gap-4">
          {feedback ? <ActionFeedback feedback={feedback} /> : <p className="text-sm text-fg-muted">{t("loading")}</p>}
          <Button variant="secondary" className="self-end" onClick={onClose}>
            {tCommon("cancel")}
          </Button>
        </div>
      )}
    </Dialog>
  );
}
