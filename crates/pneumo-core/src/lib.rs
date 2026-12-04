//! Pneumo's core: tracker state, the policy every role follows, and the
//! commands and queries every front end calls. It does no user I/O.

pub mod config;
pub mod doc;
pub mod feature;
pub mod glob;
pub mod hook;
pub mod model;
pub mod policy;
pub mod shell;

#[cfg(test)]
mod sync;
