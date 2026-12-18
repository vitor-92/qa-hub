//! Workspace detail and member management: changing roles, removing members
//! and leaving, with every rule of the role matrix that guards them.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use axum::http::StatusCode;
use common::{TestApp, TestUser};
use serde_json::{Value, json};
use sqlx::PgPool;

fn workspace_path(workspace_id: &str) -> String {
    format!("/v1/workspaces/{workspace_id}")
}

fn member_path(workspace_id: &str, user_id: &str) -> String {
    format!("/v1/workspaces/{workspace_id}/members/{user_id}")
}

/// Ana owns her personal workspace; everyone else joins it with a role.
async fn team(app: &TestApp, roles: &[(&str, &str)]) -> (TestUser, Vec<TestUser>) {
    let ana = app.register("Ana Souza").await;
    let mut members = Vec::new();
    for (name, role) in roles {
        let member = app.register(name).await;
        app.add_member(&ana, &member, role).await;
        members.push(member);
    }
    (ana, members)
}

async fn role_of(app: &TestApp, owner: &TestUser, user: &TestUser) -> Option<String> {
    let members = app
        .get(
            &format!("/v1/workspaces/{}/members", owner.workspace_id),
            Some(&owner.cookie),
        )
        .await;
    members
        .body
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["user_id"] == user.id.as_str())
        .map(|m| m["role"].as_str().unwrap().to_owned())
}

fn strings(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect()
}

// --- Workspace detail -------------------------------------------------------

#[sqlx::test]
async fn the_owner_sees_every_permission_and_the_workspace_counts(db: PgPool) {
    let app = TestApp::new(db);
    let (ana, _) = team(&app, &[("Tina Tester", "tester")]).await;
    app.create_project(&ana, "WEB", "Web").await;
    let archived = app.create_project(&ana, "OLD", "Legacy").await;
    app.patch(
        &format!("/v1/workspaces/{}/projects/{archived}", ana.workspace_id),
        json!({ "archived": true }),
        Some(&ana.cookie),
    )
    .await;

    let detail = app
        .get(&workspace_path(&ana.workspace_id), Some(&ana.cookie))
        .await;

    assert_eq!(detail.status, StatusCode::OK, "{}", detail.body);
    assert_eq!(detail.body["workspace"]["id"], ana.workspace_id.as_str());
    assert_eq!(detail.body["role"], "owner");
    assert_eq!(
        strings(&detail.body["permissions"]),
        [
            "read",
            "execute_tests",
            "write_tests",
            "manage_cycles",
            "run_agents",
            "manage_projects",
            "manage_integrations",
            "manage_members",
            "manage_workspace"
        ]
    );
    assert_eq!(
        strings(&detail.body["grantable_roles"]),
        ["owner", "admin", "lead", "tester", "viewer"]
    );
    assert_eq!(detail.body["member_count"], 2);
    assert_eq!(detail.body["active_project_count"], 1);
}

#[sqlx::test]
async fn each_role_sees_its_own_permissions_and_grantable_roles(db: PgPool) {
    let app = TestApp::new(db);
    let (ana, members) = team(
        &app,
        &[
            ("Adam Admin", "admin"),
            ("Leo Lead", "lead"),
            ("Tina Tester", "tester"),
            ("Vera Viewer", "viewer"),
        ],
    )
    .await;

    let expected: [(&str, &[&str], &[&str]); 4] = [
        (
            "admin",
            &[
                "read",
                "execute_tests",
                "write_tests",
                "manage_cycles",
                "run_agents",
                "manage_projects",
                "manage_integrations",
                "manage_members",
            ],
            &["admin", "lead", "tester", "viewer"],
        ),
        (
            "lead",
            &[
                "read",
                "execute_tests",
                "write_tests",
                "manage_cycles",
                "run_agents",
                "manage_projects",
            ],
            &[],
        ),
        (
            "tester",
            &["read", "execute_tests", "write_tests", "run_agents"],
            &[],
        ),
        ("viewer", &["read"], &[]),
    ];

    for (member, (role, permissions, grantable)) in members.iter().zip(expected) {
        let detail = app
            .get(&workspace_path(&ana.workspace_id), Some(&member.cookie))
            .await;
        assert_eq!(detail.status, StatusCode::OK);
        assert_eq!(detail.body["role"], role);
        assert_eq!(strings(&detail.body["permissions"]), permissions, "{role}");
        assert_eq!(
            strings(&detail.body["grantable_roles"]),
            grantable,
            "{role}"
        );
    }
}

#[sqlx::test]
async fn workspace_detail_hides_other_tenants_and_needs_a_session(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let mallory = app.register("Mallory Stone").await;

    let outsider = app
        .get(&workspace_path(&ana.workspace_id), Some(&mallory.cookie))
        .await;
    let anonymous = app.get(&workspace_path(&ana.workspace_id), None).await;
    let unknown = app
        .get(
            &workspace_path(&uuid::Uuid::now_v7().to_string()),
            Some(&ana.cookie),
        )
        .await;

    assert_eq!(outsider.status, StatusCode::NOT_FOUND);
    assert_eq!(outsider.error_code(), "not_found");
    assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
}

// --- Changing roles -----------------------------------------------------------

#[sqlx::test]
async fn an_admin_changes_a_members_role_and_the_change_is_audited(db: PgPool) {
    let app = TestApp::new(db);
    let (ana, members) = team(&app, &[("Adam Admin", "admin"), ("Tina Tester", "tester")]).await;
    let (adam, tina) = (&members[0], &members[1]);

    let response = app
        .patch(
            &member_path(&ana.workspace_id, &tina.id),
            json!({ "role": "lead" }),
            Some(&adam.cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::OK, "{}", response.body);
    assert_eq!(response.body["user_id"], tina.id.as_str());
    assert_eq!(response.body["role"], "lead");
    assert_eq!(response.body["email"], tina.email.as_str());
    assert_eq!(role_of(&app, &ana, tina).await.as_deref(), Some("lead"));

    let (actor, metadata): (uuid::Uuid, Value) = sqlx::query_as(
        "select actor_id, metadata from audit_log where action = 'member.role_changed'",
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(actor.to_string(), adam.id);
    assert_eq!(
        metadata,
        json!({ "role": "lead", "previous_role": "tester" })
    );
}

#[sqlx::test]
async fn setting_the_same_role_again_changes_nothing_and_is_not_audited(db: PgPool) {
    let app = TestApp::new(db);
    let (ana, members) = team(&app, &[("Tina Tester", "tester")]).await;
    let before = app.audit_actions().await;

    let response = app
        .patch(
            &member_path(&ana.workspace_id, &members[0].id),
            json!({ "role": "tester" }),
            Some(&ana.cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(app.audit_actions().await, before);
}

#[sqlx::test]
async fn roles_without_manage_members_cannot_change_roles(db: PgPool) {
    let app = TestApp::new(db);
    let (ana, members) = team(
        &app,
        &[
            ("Leo Lead", "lead"),
            ("Tina Tester", "tester"),
            ("Vera Viewer", "viewer"),
            ("Tom Target", "viewer"),
        ],
    )
    .await;
    let target = &members[3];

    for actor in &members[..3] {
        let response = app
            .patch(
                &member_path(&ana.workspace_id, &target.id),
                json!({ "role": "tester" }),
                Some(&actor.cookie),
            )
            .await;
        assert_eq!(response.status, StatusCode::FORBIDDEN, "{}", actor.email);
        assert_eq!(response.error_code(), "forbidden");
    }

    // Promoting yourself is no exception.
    let self_promotion = app
        .patch(
            &member_path(&ana.workspace_id, &members[2].id),
            json!({ "role": "admin" }),
            Some(&members[2].cookie),
        )
        .await;
    assert_eq!(self_promotion.status, StatusCode::FORBIDDEN);
    assert_eq!(role_of(&app, &ana, target).await.as_deref(), Some("viewer"));
}

#[sqlx::test]
async fn an_admin_can_neither_touch_an_owner_nor_create_one(db: PgPool) {
    let app = TestApp::new(db);
    let (ana, members) = team(&app, &[("Adam Admin", "admin"), ("Tina Tester", "tester")]).await;
    let (adam, tina) = (&members[0], &members[1]);

    let demote_owner = app
        .patch(
            &member_path(&ana.workspace_id, &ana.id),
            json!({ "role": "viewer" }),
            Some(&adam.cookie),
        )
        .await;
    let promote_to_owner = app
        .patch(
            &member_path(&ana.workspace_id, &tina.id),
            json!({ "role": "owner" }),
            Some(&adam.cookie),
        )
        .await;
    let promote_self = app
        .patch(
            &member_path(&ana.workspace_id, &adam.id),
            json!({ "role": "owner" }),
            Some(&adam.cookie),
        )
        .await;

    assert_eq!(demote_owner.status, StatusCode::FORBIDDEN);
    assert_eq!(promote_to_owner.status, StatusCode::FORBIDDEN);
    assert_eq!(promote_self.status, StatusCode::FORBIDDEN);
    assert_eq!(role_of(&app, &ana, &ana).await.as_deref(), Some("owner"));
}

#[sqlx::test]
async fn an_admin_may_step_down_to_a_lower_role(db: PgPool) {
    let app = TestApp::new(db);
    let (ana, members) = team(&app, &[("Adam Admin", "admin")]).await;

    let response = app
        .patch(
            &member_path(&ana.workspace_id, &members[0].id),
            json!({ "role": "viewer" }),
            Some(&members[0].cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(response.body["role"], "viewer");
}

#[sqlx::test]
async fn the_last_owner_cannot_demote_themselves_and_nothing_is_audited(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let before = app.audit_actions().await;

    let response = app
        .patch(
            &member_path(&ana.workspace_id, &ana.id),
            json!({ "role": "admin" }),
            Some(&ana.cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::CONFLICT);
    assert_eq!(response.error_code(), "last_owner");
    assert_eq!(
        response.body["error"]["message"],
        "a workspace must keep at least one owner"
    );
    assert_eq!(app.audit_actions().await, before);
}

#[sqlx::test]
async fn an_owner_promotes_a_successor_and_then_steps_down(db: PgPool) {
    let app = TestApp::new(db);
    let (ana, members) = team(&app, &[("Olga Owner", "admin")]).await;
    let olga = &members[0];

    let promote = app
        .patch(
            &member_path(&ana.workspace_id, &olga.id),
            json!({ "role": "owner" }),
            Some(&ana.cookie),
        )
        .await;
    let step_down = app
        .patch(
            &member_path(&ana.workspace_id, &ana.id),
            json!({ "role": "admin" }),
            Some(&ana.cookie),
        )
        .await;
    // Olga is now the only owner, so the same move is refused for her.
    let last_one = app
        .patch(
            &member_path(&ana.workspace_id, &olga.id),
            json!({ "role": "admin" }),
            Some(&olga.cookie),
        )
        .await;

    assert_eq!(promote.status, StatusCode::OK);
    assert_eq!(step_down.status, StatusCode::OK);
    assert_eq!(last_one.status, StatusCode::CONFLICT);
    assert_eq!(last_one.error_code(), "last_owner");
}

#[sqlx::test]
async fn changing_the_role_of_someone_outside_the_workspace_is_a_404(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let outsider = app.register("Otto Outsider").await;

    let response = app
        .patch(
            &member_path(&ana.workspace_id, &outsider.id),
            json!({ "role": "tester" }),
            Some(&ana.cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::NOT_FOUND);
    assert_eq!(response.body["error"]["message"], "member not found");
}

#[sqlx::test]
async fn an_unknown_role_is_rejected(db: PgPool) {
    let app = TestApp::new(db);
    let (ana, members) = team(&app, &[("Tina Tester", "tester")]).await;

    let response = app
        .patch(
            &member_path(&ana.workspace_id, &members[0].id),
            json!({ "role": "superuser" }),
            Some(&ana.cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::BAD_REQUEST);
    assert_eq!(response.error_code(), "bad_request");
}

#[sqlx::test]
async fn a_non_member_gets_404_when_managing_members(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let mallory = app.register("Mallory Stone").await;

    let patch = app
        .patch(
            &member_path(&ana.workspace_id, &ana.id),
            json!({ "role": "viewer" }),
            Some(&mallory.cookie),
        )
        .await;
    let delete = app
        .delete(
            &member_path(&ana.workspace_id, &ana.id),
            Some(&mallory.cookie),
        )
        .await;

    assert_eq!(patch.status, StatusCode::NOT_FOUND);
    assert_eq!(delete.status, StatusCode::NOT_FOUND);
    assert_eq!(role_of(&app, &ana, &ana).await.as_deref(), Some("owner"));
}

// --- Removing members and leaving -------------------------------------------

#[sqlx::test]
async fn an_admin_removes_a_member_who_then_loses_access(db: PgPool) {
    let app = TestApp::new(db);
    let (ana, members) = team(&app, &[("Adam Admin", "admin"), ("Tina Tester", "tester")]).await;
    let (adam, tina) = (&members[0], &members[1]);

    let response = app
        .delete(
            &member_path(&ana.workspace_id, &tina.id),
            Some(&adam.cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::NO_CONTENT);
    assert_eq!(role_of(&app, &ana, tina).await, None);
    let after = app
        .get(&workspace_path(&ana.workspace_id), Some(&tina.cookie))
        .await;
    assert_eq!(after.status, StatusCode::NOT_FOUND);
    assert_eq!(
        app.audit_actions().await.last().map(String::as_str),
        Some("member.removed")
    );
}

#[sqlx::test]
async fn roles_without_manage_members_cannot_remove_others(db: PgPool) {
    let app = TestApp::new(db);
    let (ana, members) = team(
        &app,
        &[
            ("Leo Lead", "lead"),
            ("Tina Tester", "tester"),
            ("Vera Viewer", "viewer"),
            ("Tom Target", "viewer"),
        ],
    )
    .await;
    let target = &members[3];

    for actor in &members[..3] {
        let response = app
            .delete(
                &member_path(&ana.workspace_id, &target.id),
                Some(&actor.cookie),
            )
            .await;
        assert_eq!(response.status, StatusCode::FORBIDDEN, "{}", actor.email);
    }
    assert_eq!(role_of(&app, &ana, target).await.as_deref(), Some("viewer"));
}

#[sqlx::test]
async fn an_admin_cannot_remove_an_owner(db: PgPool) {
    let app = TestApp::new(db);
    let (ana, members) = team(&app, &[("Adam Admin", "admin")]).await;

    let response = app
        .delete(
            &member_path(&ana.workspace_id, &ana.id),
            Some(&members[0].cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::FORBIDDEN);
    assert_eq!(role_of(&app, &ana, &ana).await.as_deref(), Some("owner"));
}

#[sqlx::test]
async fn any_member_may_leave_a_workspace(db: PgPool) {
    let app = TestApp::new(db);
    let (ana, members) = team(&app, &[("Vera Viewer", "viewer")]).await;
    let vera = &members[0];

    let response = app
        .delete(
            &member_path(&ana.workspace_id, &vera.id),
            Some(&vera.cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::NO_CONTENT);
    let me = app.get("/v1/me", Some(&vera.cookie)).await;
    assert_eq!(me.body["memberships"].as_array().unwrap().len(), 1);
    assert_eq!(
        app.audit_actions().await.last().map(String::as_str),
        Some("member.left")
    );
}

#[sqlx::test]
async fn the_last_owner_can_neither_leave_nor_be_removed(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;

    let leave = app
        .delete(&member_path(&ana.workspace_id, &ana.id), Some(&ana.cookie))
        .await;

    assert_eq!(leave.status, StatusCode::CONFLICT);
    assert_eq!(leave.error_code(), "last_owner");
    assert_eq!(role_of(&app, &ana, &ana).await.as_deref(), Some("owner"));
}

#[sqlx::test]
async fn an_owner_may_remove_another_owner(db: PgPool) {
    let app = TestApp::new(db);
    let (ana, members) = team(&app, &[("Olga Owner", "owner")]).await;

    let response = app
        .delete(
            &member_path(&ana.workspace_id, &members[0].id),
            Some(&ana.cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::NO_CONTENT);
    assert_eq!(role_of(&app, &ana, &members[0]).await, None);
}

#[sqlx::test]
async fn removing_someone_who_is_not_a_member_is_a_404(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let outsider = app.register("Otto Outsider").await;

    let response = app
        .delete(
            &member_path(&ana.workspace_id, &outsider.id),
            Some(&ana.cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn a_viewer_cannot_probe_membership_through_remove(db: PgPool) {
    let app = TestApp::new(db);
    let (ana, members) = team(&app, &[("Vera Viewer", "viewer")]).await;
    let outsider = app.register("Otto Outsider").await;

    // Member or not, the answer is the same: not allowed.
    let member = app
        .delete(
            &member_path(&ana.workspace_id, &ana.id),
            Some(&members[0].cookie),
        )
        .await;
    let stranger = app
        .delete(
            &member_path(&ana.workspace_id, &outsider.id),
            Some(&members[0].cookie),
        )
        .await;

    assert_eq!(member.status, StatusCode::FORBIDDEN);
    assert_eq!(stranger.status, StatusCode::FORBIDDEN);
}

// --- Adding members (shares the same rules) ---------------------------------

#[sqlx::test]
async fn adding_and_re_adding_a_member_is_audited_as_added_then_changed(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let tina = app.register("Tina Tester").await;

    app.add_member(&ana, &tina, "tester").await;
    app.add_member(&ana, &tina, "lead").await;

    let actions = app.audit_actions().await;
    assert_eq!(actions, ["member.added", "member.role_changed"]);
    assert_eq!(role_of(&app, &ana, &tina).await.as_deref(), Some("lead"));
}

#[sqlx::test]
async fn adding_yourself_with_a_lower_role_cannot_demote_the_last_owner(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;

    let response = app
        .post(
            &format!("/v1/workspaces/{}/members", ana.workspace_id),
            json!({ "email": ana.email, "role": "viewer" }),
            Some(&ana.cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::CONFLICT);
    assert_eq!(response.error_code(), "last_owner");
}
