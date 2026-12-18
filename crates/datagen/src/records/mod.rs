//! Composite records: addresses, people and companies.

pub mod address;
pub mod company;
pub mod person;
pub(crate) mod phone;
pub(crate) mod text;

pub use address::Address;
pub use company::Company;
pub use person::{Person, Sex};
