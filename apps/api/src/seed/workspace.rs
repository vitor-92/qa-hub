use anyhow::Result;
use serde_json::json;
use sqlx::PgConnection;

use super::{DEMO_EMAIL, SectionReport, SeedContext, WORKSPACE_SLUG};
use crate::{
    db::{self, audit::AuditEntry},
    domain::Role,
};

const WORKSPACE_NAME: &str = "Acme QA";

/// Role of each seeded account in the demo workspace.
const MEMBERS: [(&str, Role); 5] = [
    (DEMO_EMAIL, Role::Owner),
    ("admin@qahub.dev", Role::Admin),
    ("lead@qahub.dev", Role::Lead),
    ("tester@qahub.dev", Role::Tester),
    ("viewer@qahub.dev", Role::Viewer),
];

/// Creates the "Acme QA" workspace and puts every seeded account in it with
/// its role, restoring roles that were changed by hand.
pub(super) async fn seed(conn: &mut PgConnection, ctx: &mut SeedContext) -> Result<()> {
    let mut report = SectionReport::new("workspace");
    let owner_id = ctx.user(DEMO_EMAIL)?;

    let workspace = match db::workspaces::find_by_slug(&mut *conn, WORKSPACE_SLUG).await? {
        Some(workspace) => {
            report.unchanged += 1;
            workspace
        }
        None => {
            let workspace =
                db::workspaces::insert(&mut *conn, WORKSPACE_NAME, WORKSPACE_SLUG).await?;
            db::audit::record(
                &mut *conn,
                AuditEntry {
                    workspace_id: workspace.id,
                    actor_id: owner_id,
                    action: "workspace.created",
                    entity_type: "workspace",
                    entity_id: workspace.id,
                    metadata: json!({ "name": workspace.name, "source": "seed" }),
                },
            )
            .await?;
            report.created += 1;
            workspace
        }
    };

    for (email, role) in MEMBERS {
        let user_id = ctx.user(email)?;
        let current = db::workspaces::find_role(&mut *conn, workspace.id, user_id).await?;
        if current == Some(role) {
            report.unchanged += 1;
            continue;
        }

        db::workspaces::upsert_member(&mut *conn, workspace.id, user_id, role).await?;
        db::audit::record(
            &mut *conn,
            AuditEntry {
                workspace_id: workspace.id,
                actor_id: owner_id,
                action: if current.is_some() {
                    "member.role_changed"
                } else {
                    "member.added"
                },
                entity_type: "user",
                entity_id: user_id,
                metadata: json!({ "role": role, "previous_role": current, "source": "seed" }),
            },
        )
        .await?;
        if current.is_some() {
            report.updated += 1;
        } else {
            report.created += 1;
        }
    }

    ctx.workspace_id = Some(workspace.id);
    ctx.report.push(report);
    Ok(())
}
