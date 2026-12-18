//! An async client for Jira Cloud (REST API v3) and Confluence Cloud (REST
//! API v2), plus the converters QA Hub needs to write to them: Markdown to
//! ADF for Jira, Markdown to storage format for Confluence, and a bug report
//! builder for failed executions.
//!
//! The client authenticates with an account e-mail and an API token (HTTP
//! Basic), sets timeouts, retries once on 429/503 honouring `Retry-After`,
//! and maps Atlassian's error bodies to a typed [`Error`].
//!
//! ```no_run
//! # async fn demo() -> qa_hub_atlassian::Result<()> {
//! use qa_hub_atlassian::adf::markdown_to_adf;
//! use qa_hub_atlassian::jira::{CreateIssue, IdOrName};
//! use qa_hub_atlassian::{AtlassianClient, AtlassianSite};
//!
//! let site = AtlassianSite::new("https://acme.atlassian.net", "qa@acme.com", "api-token")?;
//! let client = AtlassianClient::new(site)?;
//!
//! let created = client
//!     .jira()
//!     .create_issue(&CreateIssue {
//!         project_key: "QA".into(),
//!         issue_type: IdOrName::Name("Bug".into()),
//!         summary: "Checkout fails with Pix".into(),
//!         description: markdown_to_adf("Steps:\n\n1. Add an item\n2. Pay with **Pix**"),
//!         labels: vec!["qa-hub".into()],
//!         priority: None,
//!         extra_fields: Default::default(),
//!     })
//!     .await?;
//! println!("{} {}", created.key, created.url);
//! # Ok(())
//! # }
//! ```

pub mod adf;
pub mod bug_report;
mod client;
pub mod confluence;
mod error;
pub mod jira;
mod site;
pub mod storage;

pub use adf::{Adf, markdown_to_adf};
pub use bug_report::{BugReport, BugReportLink, BugReportStep, StepStatus, bug_report_adf};
pub use client::{AtlassianClient, ClientOptions, USER_AGENT};
pub use error::{Error, Result};
pub use site::AtlassianSite;
pub use storage::markdown_to_storage;
