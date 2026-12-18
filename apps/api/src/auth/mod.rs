//! Authentication: password hashing, opaque session tokens and the extractor
//! that turns a request into an authenticated user.

pub mod extractor;
pub mod password;
pub mod session;

pub use extractor::CurrentUser;

/// Name of the httpOnly cookie that carries the session token.
pub const SESSION_COOKIE: &str = "qa_session";
