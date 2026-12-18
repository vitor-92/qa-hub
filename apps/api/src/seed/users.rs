use anyhow::Result;
use sqlx::PgConnection;

use super::{DEMO_EMAIL, DEMO_PASSWORD, SectionReport, SeedContext};
use crate::{auth::password, db};

/// One account per role, so every permission level can be tried by hand.
pub(super) const USERS: [(&str, &str); 5] = [
    (DEMO_EMAIL, "Demo QA"),
    ("admin@qahub.dev", "Alex Admin"),
    ("lead@qahub.dev", "Lena Lead"),
    ("tester@qahub.dev", "Theo Tester"),
    ("viewer@qahub.dev", "Vera Viewer"),
];

/// Creates the demo accounts. An account that already exists keeps its name;
/// its password is reset to the demo password only if it no longer matches.
pub(super) async fn seed(conn: &mut PgConnection, ctx: &mut SeedContext) -> Result<()> {
    let mut report = SectionReport::new("users");

    for (email, name) in USERS {
        let id = match db::users::find_by_email(&mut *conn, email).await? {
            Some(user) => {
                // A hash that cannot even be parsed counts as a mismatch.
                let matches = password::verify(DEMO_PASSWORD.into(), user.password_hash)
                    .await
                    .unwrap_or(false);
                if matches {
                    report.unchanged += 1;
                } else {
                    let hash = password::hash(DEMO_PASSWORD.into()).await?;
                    db::users::update_password(&mut *conn, user.id, &hash).await?;
                    report.updated += 1;
                }
                user.id
            }
            None => {
                let hash = password::hash(DEMO_PASSWORD.into()).await?;
                report.created += 1;
                db::users::insert(&mut *conn, email, name, &hash).await?.id
            }
        };
        ctx.users.insert(email, id);
    }

    ctx.report.push(report);
    Ok(())
}
