//! Test cycles and executions: statuses and the rules between them.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Where a cycle is in its life. People set it; the API only moves a
/// `planned` cycle to `in_progress` when its first result is recorded.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, ToSchema, sqlx::Type,
)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "test_cycle_status", rename_all = "snake_case")]
pub enum CycleStatus {
    #[default]
    Planned,
    InProgress,
    Done,
}

/// The result of an execution, or of one attempt at it.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, ToSchema, sqlx::Type,
)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "test_execution_status", rename_all = "snake_case")]
pub enum ExecutionStatus {
    /// No attempt yet.
    #[default]
    NotRun,
    InProgress,
    Passed,
    Failed,
    Blocked,
    Skipped,
}

impl ExecutionStatus {
    pub const ALL: [Self; 6] = [
        Self::NotRun,
        Self::InProgress,
        Self::Passed,
        Self::Failed,
        Self::Blocked,
        Self::Skipped,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotRun => "not_run",
            Self::InProgress => "in_progress",
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Blocked => "blocked",
            Self::Skipped => "skipped",
        }
    }

    #[must_use]
    pub fn parse(input: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == input.trim())
    }

    /// A result someone recorded, as opposed to `not_run` or `in_progress`.
    #[must_use]
    pub const fn is_final(self) -> bool {
        matches!(
            self,
            Self::Passed | Self::Failed | Self::Blocked | Self::Skipped
        )
    }
}

/// The outcome of one step in an attempt.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, ToSchema, sqlx::Type,
)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "test_step_status", rename_all = "snake_case")]
pub enum StepStatus {
    #[default]
    NotRun,
    Passed,
    Failed,
    Blocked,
    Skipped,
}

/// The overall status the step results point to, which the player offers
/// and a person may override:
///
/// - any failed step makes the execution `failed`;
/// - otherwise any blocked step makes it `blocked`;
/// - every step passed (skipped ones aside, as long as one passed) makes it
///   `passed`; every step skipped makes it `skipped`;
/// - some steps recorded and others not yet is `in_progress`;
/// - no step recorded, or a case without steps, suggests nothing.
#[must_use]
pub fn suggest_status(steps: &[StepStatus]) -> Option<ExecutionStatus> {
    let has = |status| steps.contains(&status);
    if has(StepStatus::Failed) {
        return Some(ExecutionStatus::Failed);
    }
    if has(StepStatus::Blocked) {
        return Some(ExecutionStatus::Blocked);
    }
    let recorded = steps.iter().filter(|s| **s != StepStatus::NotRun).count();
    if recorded == 0 {
        return None;
    }
    if recorded < steps.len() {
        return Some(ExecutionStatus::InProgress);
    }
    if has(StepStatus::Passed) {
        Some(ExecutionStatus::Passed)
    } else {
        Some(ExecutionStatus::Skipped)
    }
}

/// `{PROJECT_KEY}-C{number}`, such as `CHK-C3`.
#[must_use]
pub fn cycle_key(project_key: &str, number: i32) -> String {
    format!("{project_key}-C{number}")
}

/// Whether `value` looks like a cycle key (`CHK-C3`), as opposed to an id.
#[must_use]
pub fn is_cycle_key(value: &str) -> bool {
    value.rsplit_once("-C").is_some_and(|(project, number)| {
        !project.is_empty() && !number.is_empty() && number.chars().all(|c| c.is_ascii_digit())
    })
}

#[cfg(test)]
mod tests {
    use super::{ExecutionStatus as E, StepStatus as S, *};

    #[test]
    fn any_failed_step_fails_the_execution() {
        assert_eq!(
            suggest_status(&[S::Passed, S::Failed, S::Blocked]),
            Some(E::Failed)
        );
        assert_eq!(suggest_status(&[S::NotRun, S::Failed]), Some(E::Failed));
    }

    #[test]
    fn a_blocked_step_blocks_it_when_nothing_failed() {
        assert_eq!(
            suggest_status(&[S::Passed, S::Blocked, S::NotRun]),
            Some(E::Blocked)
        );
    }

    #[test]
    fn all_passed_passes_and_skipped_steps_do_not_hold_it_back() {
        assert_eq!(suggest_status(&[S::Passed, S::Passed]), Some(E::Passed));
        assert_eq!(suggest_status(&[S::Passed, S::Skipped]), Some(E::Passed));
        assert_eq!(suggest_status(&[S::Skipped, S::Skipped]), Some(E::Skipped));
    }

    #[test]
    fn partial_results_are_in_progress_and_none_suggest_nothing() {
        assert_eq!(suggest_status(&[S::Passed, S::NotRun]), Some(E::InProgress));
        assert_eq!(suggest_status(&[S::NotRun, S::NotRun]), None);
        assert_eq!(suggest_status(&[]), None);
    }

    #[test]
    fn statuses_round_trip_through_their_names() {
        for status in E::ALL {
            assert_eq!(E::parse(status.as_str()), Some(status));
            assert_eq!(
                serde_json::to_value(status).unwrap(),
                serde_json::json!(status.as_str())
            );
        }
        assert!(E::Failed.is_final());
        assert!(!E::InProgress.is_final());
    }

    #[test]
    fn cycle_keys_use_a_c() {
        assert_eq!(cycle_key("CHK", 3), "CHK-C3");
        assert!(is_cycle_key("CHK-C3"));
        assert!(is_cycle_key("MY-APP-C12"));
        assert!(!is_cycle_key("CHK-T3"));
        assert!(!is_cycle_key("CHK-C"));
    }
}
