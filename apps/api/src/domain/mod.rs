//! Pure domain types. Nothing in here touches the database or HTTP, which
//! keeps the rules easy to unit test.

pub mod membership;
pub mod project_key;
pub mod role;
pub mod slug;

pub use project_key::ProjectKey;
pub use role::{Permission, Role};
