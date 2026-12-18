use anyhow::Result;
use serde_json::json;
use sqlx::PgConnection;

use super::{DEMO_EMAIL, SectionReport, SeedContext};
use crate::db::{self, audit::AuditEntry};

const PROJECTS: [(&str, &str, &str); 3] = [
    (
        "CHK",
        "Checkout",
        "Cart, payment and order confirmation on the web store.",
    ),
    ("MOB", "Mobile App", "The iOS and Android shopping app."),
    (
        "API",
        "Public API",
        "REST API used by partners and the mobile app.",
    ),
];

/// Creates the demo projects. Existing ones, archived or not, are left alone.
pub(super) async fn seed(conn: &mut PgConnection, ctx: &mut SeedContext) -> Result<()> {
    let mut report = SectionReport::new("projects");
    let workspace_id = ctx.workspace()?;
    let actor_id = ctx.user(DEMO_EMAIL)?;

    for (key, name, description) in PROJECTS {
        let Some(project) =
            db::projects::insert_if_missing(&mut *conn, workspace_id, key, name, description)
                .await?
        else {
            report.unchanged += 1;
            continue;
        };

        db::audit::record(
            &mut *conn,
            AuditEntry {
                workspace_id,
                actor_id,
                action: "project.created",
                entity_type: "project",
                entity_id: project.id,
                metadata: json!({ "key": project.key, "name": project.name, "source": "seed" }),
            },
        )
        .await?;
        report.created += 1;
    }

    ctx.report.push(report);
    Ok(())
}
