//! QA Hub API.
//!
//! The crate is a library plus thin binaries so integration tests can build
//! the exact router that production serves.
//!
//! Layers, from the outside in:
//! - [`http`]: routing, request validation, DTOs and the OpenAPI document
//! - [`auth`]: sessions, password hashing and the authenticated-user extractor
//! - [`db`]: SQL, one module per aggregate
//! - [`domain`]: pure rules (roles and permissions, slugs, project keys)
//! - [`storage`]: the evidence blob store (S3, local disk or memory)
//! - [`integrations`]: Jira and Confluence clients, secret encryption and caches
//!
//! [`agents`] talks to the agents service and follows AI runs in the
//! background. [`seed`] holds the demo data behind `pnpm db:seed`.

pub mod agents;
pub mod auth;
pub mod config;
pub mod db;
pub mod domain;
pub mod error;
pub mod http;
pub mod integrations;
pub mod seed;
pub mod state;
pub mod storage;
pub mod telemetry;
