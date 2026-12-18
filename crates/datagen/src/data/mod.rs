//! Embedded reference data. Everything here is either public reference
//! information (states, area codes, CEP ranges) or deliberately generic
//! (street names, company words), so generated records never point at a
//! real person or address.

pub(crate) mod companies;
pub(crate) mod names;
pub(crate) mod streets;
pub mod uf;
