//! Pure domain types. Nothing in here touches the database or HTTP, which
//! keeps the rules easy to unit test.

pub mod case_csv;
pub mod membership;
pub mod project_key;
pub mod role;
pub mod slug;
pub mod test_case;

pub use project_key::ProjectKey;
pub use role::{Permission, Role};
