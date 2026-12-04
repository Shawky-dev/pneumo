//! Pneumo's core: tracker state, the policy every role follows, and the
//! commands and queries every front end calls. It does no user I/O.

pub mod commands;
pub mod config;
pub mod doc;
pub mod feature;
pub mod git;
pub mod glob;
pub mod hook;
pub mod model;
pub mod opencode;
pub mod planner;
pub mod plans;
pub mod policy;
pub mod setup;
pub mod shell;
pub mod tracker;
pub mod usage;
pub mod view;

#[cfg(test)]
mod sync;

/// Resolves `.` and `..` lexically, so `root/../elsewhere` can't pass as
/// inside the root.
pub(crate) fn normalize(path: &std::path::Path) -> std::path::PathBuf {
    use std::path::Component;
    let mut out = std::path::PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}
