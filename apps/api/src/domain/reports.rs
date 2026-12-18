//! The arithmetic behind the reports: status counts and pass rate, the
//! flaky-test score, and requirement coverage. Pure functions, so the
//! numbers on screen are pinned down by unit tests rather than by SQL.

use serde::Serialize;
use utoipa::ToSchema;

use super::execution::ExecutionStatus;

/// How many executions are in each status.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, ToSchema)]
pub struct StatusCounts {
    pub not_run: i64,
    pub in_progress: i64,
    pub passed: i64,
    pub failed: i64,
    pub blocked: i64,
    pub skipped: i64,
}

impl StatusCounts {
    pub fn add(&mut self, status: ExecutionStatus, count: i64) {
        let slot = match status {
            ExecutionStatus::NotRun => &mut self.not_run,
            ExecutionStatus::InProgress => &mut self.in_progress,
            ExecutionStatus::Passed => &mut self.passed,
            ExecutionStatus::Failed => &mut self.failed,
            ExecutionStatus::Blocked => &mut self.blocked,
            ExecutionStatus::Skipped => &mut self.skipped,
        };
        *slot += count;
    }

    #[must_use]
    pub const fn total(&self) -> i64 {
        self.not_run + self.in_progress + self.passed + self.failed + self.blocked + self.skipped
    }

    /// Executions with a verdict on the product: passed, failed or blocked.
    /// Skipped ones say nothing about quality and are left out.
    #[must_use]
    pub const fn executed(&self) -> i64 {
        self.passed + self.failed + self.blocked
    }

    /// Passed ÷ executed, from 0 to 1; `None` before anything was executed.
    #[must_use]
    pub fn pass_rate(&self) -> Option<f64> {
        let executed = self.executed();
        (executed > 0).then(|| self.passed as f64 / executed as f64)
    }

    /// Share of executions with a final result (skipped included), 0 to 1.
    #[must_use]
    pub fn progress(&self) -> f64 {
        let total = self.total();
        let done = self.executed() + self.skipped;
        if total == 0 {
            0.0
        } else {
            done as f64 / total as f64
        }
    }
}

impl FromIterator<ExecutionStatus> for StatusCounts {
    fn from_iter<I: IntoIterator<Item = ExecutionStatus>>(iter: I) -> Self {
        let mut counts = Self::default();
        for status in iter {
            counts.add(status, 1);
        }
        counts
    }
}

/// Settings of the flaky-test detection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlakyConfig {
    /// How many of the most recent passed or failed attempts are looked at.
    pub window: usize,
    /// Fewer attempts than this are not enough evidence to call a case flaky.
    pub min_attempts: usize,
    /// Flip rate from which a case counts as flaky.
    pub threshold: f64,
}

impl Default for FlakyConfig {
    fn default() -> Self {
        Self {
            window: 10,
            min_attempts: 4,
            threshold: 0.4,
        }
    }
}

/// How unstable a case's recent results are.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, ToSchema)]
pub struct FlakyScore {
    /// Passed or failed attempts in the window.
    pub attempts: usize,
    /// Times the result changed between consecutive attempts.
    pub flips: usize,
    /// `flips ÷ (attempts − 1)`, from 0 (always the same) to 1 (alternating).
    pub flip_rate: f64,
    pub flaky: bool,
}

/// Scores a case from its attempts across cycles, oldest first.
///
/// Only `passed` and `failed` attempts count: blocked, skipped and unfinished
/// attempts say nothing about whether the test itself is stable. Of those,
/// the last `window` are kept, and every change between two consecutive ones
/// (passed then failed, or failed then passed) is a flip. The flip rate is
/// the share of transitions that are flips. A case that broke once and
/// stayed broken (P P P F F) has a low rate; one that alternates (P F P F)
/// has a high one. With fewer than `min_attempts` attempts the case is never
/// flagged.
#[must_use]
pub fn flaky_score(attempts: &[ExecutionStatus], config: FlakyConfig) -> FlakyScore {
    let verdicts: Vec<bool> = attempts
        .iter()
        .filter_map(|status| match status {
            ExecutionStatus::Passed => Some(true),
            ExecutionStatus::Failed => Some(false),
            _ => None,
        })
        .collect();
    let recent = &verdicts[verdicts.len().saturating_sub(config.window)..];
    let flips = recent.windows(2).filter(|pair| pair[0] != pair[1]).count();
    let transitions = recent.len().saturating_sub(1);
    let flip_rate = if transitions == 0 {
        0.0
    } else {
        flips as f64 / transitions as f64
    };
    FlakyScore {
        attempts: recent.len(),
        flips,
        flip_rate,
        flaky: recent.len() >= config.min_attempts.max(2) && flip_rate >= config.threshold,
    }
}

/// Where a requirement stands, judged by the latest result of each case
/// that covers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CoverageStatus {
    /// Some covering case's latest result is failed or blocked.
    Failing,
    /// Every covering case's latest result is passed.
    Passing,
    /// Nothing failing, but some covering case has no result yet (never
    /// executed, still in progress or skipped): the requirement is not
    /// covered by evidence.
    Uncovered,
}

/// Judges a requirement from the latest status of each case linked to it
/// (`None` for a case never executed).
#[must_use]
pub fn coverage_status(latest: &[Option<ExecutionStatus>]) -> CoverageStatus {
    let failing = latest.iter().any(|status| {
        matches!(
            status,
            Some(ExecutionStatus::Failed | ExecutionStatus::Blocked)
        )
    });
    if failing {
        CoverageStatus::Failing
    } else if !latest.is_empty() && latest.iter().all(|s| *s == Some(ExecutionStatus::Passed)) {
        CoverageStatus::Passing
    } else {
        CoverageStatus::Uncovered
    }
}

#[cfg(test)]
mod tests {
    use super::{ExecutionStatus as E, *};

    #[test]
    fn counts_and_pass_rate() {
        let counts: StatusCounts = [
            E::Passed,
            E::Passed,
            E::Passed,
            E::Failed,
            E::Blocked,
            E::Skipped,
            E::NotRun,
            E::InProgress,
        ]
        .into_iter()
        .collect();
        assert_eq!(counts.total(), 8);
        assert_eq!(counts.executed(), 5);
        assert_eq!(counts.pass_rate(), Some(0.6));
        // 3 passed + 1 failed + 1 blocked + 1 skipped of 8.
        assert!((counts.progress() - 0.75).abs() < f64::EPSILON);
    }

    #[test]
    fn no_executions_means_no_pass_rate() {
        let counts: StatusCounts = [E::NotRun, E::Skipped].into_iter().collect();
        assert_eq!(counts.pass_rate(), None);
        assert_eq!(StatusCounts::default().progress(), 0.0);
    }

    fn score(attempts: &[E]) -> FlakyScore {
        flaky_score(attempts, FlakyConfig::default())
    }

    #[test]
    fn alternating_results_are_flaky() {
        let result = score(&[E::Passed, E::Failed, E::Passed, E::Failed]);
        assert_eq!(result.flips, 3);
        assert!((result.flip_rate - 1.0).abs() < f64::EPSILON);
        assert!(result.flaky);

        let result = score(&[E::Failed, E::Passed, E::Passed, E::Failed]);
        assert_eq!(result.flips, 2);
        assert!(result.flaky, "{result:?}");
    }

    #[test]
    fn a_case_that_broke_and_stayed_broken_is_not_flaky() {
        let result = score(&[E::Passed, E::Passed, E::Passed, E::Failed, E::Failed]);
        assert_eq!(result.flips, 1);
        assert!((result.flip_rate - 0.25).abs() < f64::EPSILON);
        assert!(!result.flaky);
        assert!(!score(&[E::Passed; 6]).flaky);
    }

    #[test]
    fn too_few_attempts_are_never_flaky() {
        let result = score(&[E::Passed, E::Failed, E::Passed]);
        assert!((result.flip_rate - 1.0).abs() < f64::EPSILON);
        assert!(!result.flaky);
    }

    #[test]
    fn blocked_skipped_and_open_attempts_are_ignored() {
        let result = score(&[
            E::Passed,
            E::Blocked,
            E::Passed,
            E::Skipped,
            E::InProgress,
            E::Passed,
            E::Passed,
        ]);
        assert_eq!(result.attempts, 4);
        assert_eq!(result.flips, 0);
    }

    #[test]
    fn only_the_window_counts() {
        // Old instability followed by ten passes in a row.
        let mut attempts = vec![E::Failed, E::Passed, E::Failed, E::Passed];
        attempts.extend([E::Passed; 10]);
        let result = score(&attempts);
        assert_eq!(result.attempts, 10);
        assert!(!result.flaky);
    }

    #[test]
    fn coverage_is_failing_passing_or_uncovered() {
        assert_eq!(
            coverage_status(&[Some(E::Passed), Some(E::Failed)]),
            CoverageStatus::Failing
        );
        assert_eq!(
            coverage_status(&[None, Some(E::Blocked)]),
            CoverageStatus::Failing
        );
        assert_eq!(
            coverage_status(&[Some(E::Passed), Some(E::Passed)]),
            CoverageStatus::Passing
        );
        assert_eq!(
            coverage_status(&[Some(E::Passed), None]),
            CoverageStatus::Uncovered
        );
        assert_eq!(
            coverage_status(&[Some(E::Skipped)]),
            CoverageStatus::Uncovered
        );
        assert_eq!(coverage_status(&[]), CoverageStatus::Uncovered);
    }
}
