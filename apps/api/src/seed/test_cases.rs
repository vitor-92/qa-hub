//! Demo test case library: folders and test cases with steps, links and a
//! few versions each for the CHK, MOB and API projects.
//!
//! The data lives in `test_cases.json` next to this file. A project that
//! already has test cases is left alone, so the seed never duplicates them
//! and never touches cases someone created by hand.

use std::collections::HashMap;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::json;
use sqlx::PgConnection;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::{DEMO_EMAIL, SectionReport, SeedContext};
use crate::{
    db::{
        self,
        audit::AuditEntry,
        test_cases::{NewCase, VersionMeta},
    },
    domain::test_case::{
        Automation, CaseContent, CaseType, ChangeKind, Link, Priority, Source, Status, Step,
        split_folder_path,
    },
};

const DATA: &str = include_str!("test_cases.json");

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SeedFile {
    projects: Vec<SeedProject>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SeedProject {
    key: String,
    /// Every folder path, parents first.
    folders: Vec<String>,
    cases: Vec<SeedCase>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SeedCase {
    folder: String,
    title: String,
    #[serde(default)]
    objective: String,
    #[serde(default)]
    preconditions: String,
    priority: Priority,
    status: Status,
    #[serde(rename = "type")]
    case_type: CaseType,
    automation: Automation,
    #[serde(default)]
    labels: Vec<String>,
    estimated_minutes: Option<i32>,
    /// Email of a seeded account.
    owner: Option<String>,
    /// Email of the account that wrote version 1.
    author: String,
    #[serde(default)]
    steps: Vec<Step>,
    #[serde(default)]
    links: Vec<Link>,
    /// Later edits, each one a new version.
    #[serde(default)]
    revisions: Vec<Revision>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Revision {
    author: String,
    title: Option<String>,
    objective: Option<String>,
    preconditions: Option<String>,
    priority: Option<Priority>,
    status: Option<Status>,
    #[serde(rename = "type")]
    case_type: Option<CaseType>,
    automation: Option<Automation>,
    labels: Option<Vec<String>>,
    estimated_minutes: Option<i32>,
    steps: Option<Vec<Step>>,
    append_steps: Option<Vec<Step>>,
    links: Option<Vec<Link>>,
}

impl Revision {
    fn apply(&self, content: &CaseContent) -> CaseContent {
        let mut next = content.clone();
        if let Some(title) = &self.title {
            next.title.clone_from(title);
        }
        if let Some(objective) = &self.objective {
            next.objective.clone_from(objective);
        }
        if let Some(preconditions) = &self.preconditions {
            next.preconditions.clone_from(preconditions);
        }
        if let Some(priority) = self.priority {
            next.priority = priority;
        }
        if let Some(status) = self.status {
            next.status = status;
        }
        if let Some(case_type) = self.case_type {
            next.case_type = case_type;
        }
        if let Some(automation) = self.automation {
            next.automation = automation;
        }
        if let Some(labels) = &self.labels {
            next.labels.clone_from(labels);
        }
        if let Some(minutes) = self.estimated_minutes {
            next.estimated_minutes = Some(minutes);
        }
        if let Some(steps) = &self.steps {
            next.steps.clone_from(steps);
        }
        if let Some(steps) = &self.append_steps {
            next.steps.extend(steps.iter().cloned());
        }
        if let Some(links) = &self.links {
            next.links.clone_from(links);
        }
        next.normalized()
    }
}

impl SeedCase {
    /// Content of version 1 and of each revision, with the author of each.
    fn versions(&self, user: impl Fn(&str) -> Result<Uuid>) -> Result<Vec<(&str, CaseContent)>> {
        let owner_id = self.owner.as_deref().map(&user).transpose()?;
        let first = CaseContent {
            title: self.title.clone(),
            objective: self.objective.clone(),
            preconditions: self.preconditions.clone(),
            priority: self.priority,
            status: self.status,
            case_type: self.case_type,
            automation: self.automation,
            labels: self.labels.clone(),
            estimated_minutes: self.estimated_minutes,
            owner_id,
            steps: self.steps.clone(),
            links: self.links.clone(),
        }
        .normalized();

        let mut versions = vec![(self.author.as_str(), first)];
        for revision in &self.revisions {
            let Some((_, previous)) = versions.last() else {
                break;
            };
            let next = revision.apply(previous);
            if next == *previous {
                bail!("a revision of {:?} changes nothing", self.title);
            }
            versions.push((revision.author.as_str(), next));
        }
        for (_, content) in &versions {
            if let Some(problem) = content.problems().first() {
                bail!(
                    "seed case {:?}: {} {}",
                    self.title,
                    problem.field,
                    problem.message
                );
            }
        }
        Ok(versions)
    }
}

fn load() -> Result<SeedFile> {
    serde_json::from_str(DATA).context("test_cases.json is not valid seed data")
}

/// Seeds the library of each demo project that has no test cases yet.
pub(super) async fn seed(conn: &mut PgConnection, ctx: &mut SeedContext) -> Result<()> {
    let mut report = SectionReport::new("test cases");
    let workspace_id = ctx.workspace()?;
    let owner_id = ctx.user(DEMO_EMAIL)?;
    let data = load()?;
    let projects = db::projects::list(&mut *conn, workspace_id, None).await?;
    // Spread the history over the last weeks, oldest case first, so the
    // library reads like one a team has been working on.
    let now = OffsetDateTime::now_utc();

    for seed_project in &data.projects {
        let project = projects
            .iter()
            .find(|p| p.key == seed_project.key)
            .with_context(|| format!("project {} must be seeded first", seed_project.key))?;
        if db::test_cases::project_has_cases(&mut *conn, project.id).await? {
            report.unchanged += seed_project.cases.len();
            continue;
        }

        let mut folders: HashMap<String, Uuid> = HashMap::new();
        for path in &seed_project.folders {
            let names = split_folder_path(path).map_err(anyhow::Error::msg)?;
            let Some((name, parents)) = names.split_last() else {
                bail!("empty folder path in {}", seed_project.key);
            };
            let parent_id = if parents.is_empty() {
                None
            } else {
                Some(
                    *folders
                        .get(&parents.join("/"))
                        .with_context(|| format!("folder {path} is listed before its parent"))?,
                )
            };
            let folder = db::test_folders::insert(&mut *conn, project.id, parent_id, name).await?;
            folders.insert(names.join("/"), folder.id);
        }

        let count = i32::try_from(seed_project.cases.len())?;
        let first_number = db::test_cases::allocate_numbers(&mut *conn, project.id, count).await?;
        let total = seed_project.cases.len();
        for (index, case) in seed_project.cases.iter().enumerate() {
            let folder_id = if case.folder.is_empty() {
                None
            } else {
                Some(
                    *folders
                        .get(&case.folder)
                        .with_context(|| format!("unknown folder {:?}", case.folder))?,
                )
            };
            let versions = case.versions(|email| ctx.user(email))?;
            let days_ago = i64::try_from((total - index) * 2 + 3)?;
            let mut at = now - Duration::days(days_ago) + Duration::hours(9 + (index % 8) as i64);

            let mut versions = versions.into_iter();
            let Some((author, first)) = versions.next() else {
                continue;
            };
            let (case_id, key) = db::test_cases::insert(
                &mut *conn,
                NewCase {
                    project_id: project.id,
                    project_key: &project.key,
                    number: first_number + i32::try_from(index)?,
                    folder_id,
                    content: &first,
                    source: Source::Manual,
                    source_meta: None,
                    change: ChangeKind::Created,
                    actor_id: Some(ctx.user(author)?),
                    at: Some(at),
                },
            )
            .await?;
            let mut current = first;
            for (version, (author, next)) in (1..).zip(versions) {
                at += Duration::hours(26 + 5 * i64::from(version));
                db::test_cases::save_content(
                    &mut *conn,
                    case_id,
                    version,
                    &current,
                    &next,
                    VersionMeta {
                        change: ChangeKind::Edited,
                        restored_from: None,
                        author_id: Some(ctx.user(author)?),
                        at: Some(at.min(now)),
                    },
                )
                .await
                .with_context(|| format!("saving a version of {key}"))?;
                current = next;
            }
            report.created += 1;
        }

        db::audit::record(
            &mut *conn,
            AuditEntry {
                workspace_id,
                actor_id: owner_id,
                action: "test_cases.imported",
                entity_type: "project",
                entity_id: project.id,
                metadata: json!({
                    "source": "seed",
                    "created": seed_project.cases.len(),
                    "folders_created": seed_project.folders,
                }),
            },
        )
        .await?;
    }

    ctx.report.push(report);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seed::users::USERS;

    fn seeded_user(email: &str) -> Result<Uuid> {
        USERS
            .iter()
            .position(|(known, _)| *known == email)
            .map(|index| Uuid::from_u128(index as u128 + 1))
            .with_context(|| format!("{email} is not a seeded account"))
    }

    /// Catches a broken data file without a database: every case and every
    /// revision must pass the same rules the API applies.
    #[test]
    fn the_seed_data_is_valid() {
        let data = load().unwrap();
        let mut total = 0;
        for project in &data.projects {
            let mut titles = std::collections::HashSet::new();
            for path in &project.folders {
                split_folder_path(path).unwrap();
            }
            for case in &project.cases {
                assert!(
                    case.folder.is_empty() || project.folders.contains(&case.folder),
                    "{}: unknown folder {:?}",
                    case.title,
                    case.folder
                );
                assert!(titles.insert(&case.title), "duplicate title {}", case.title);
                case.versions(seeded_user).unwrap();
                total += 1;
            }
        }
        assert!(total >= 30, "only {total} cases");
        let chk = data.projects.iter().find(|p| p.key == "CHK").unwrap();
        assert!(chk.cases.iter().filter(|c| !c.revisions.is_empty()).count() >= 5);
    }
}
