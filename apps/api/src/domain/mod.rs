//! Pure domain types. Nothing in here touches the database or HTTP, which
//! keeps the rules easy to unit test.

pub mod agent_run;
pub mod bug_report;
pub mod case_csv;
pub mod cycle_export;
pub mod document;
pub mod evidence;
pub mod execution;
pub mod integration;
pub mod membership;
pub mod project_key;
pub mod reports;
pub mod role;
pub mod slug;
pub mod test_case;

pub use project_key::ProjectKey;
pub use role::{Permission, Role};
