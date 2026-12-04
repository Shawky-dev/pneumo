//! Checks a shell command against a role's shell rules, one segment at a time.
//!
//! This is a guardrail against a model drifting, not a sandbox: `bash -c` and
//! interpreters can get past it. Splitting is deliberately naive about quotes;
//! a quoted `|` or `>` makes the check stricter, never looser.

use crate::policy::{self, Action, Effect, Role};

/// Redirections that write nothing.
const HARMLESS_REDIRECTS: &[&str] = &[
    "2>&1",
    "1>&2",
    ">&2",
    "&>/dev/null",
    "2>/dev/null",
    "2> /dev/null",
    ">/dev/null",
    "> /dev/null",
];

/// `Err` carries the reason, worded for the agent that ran the command.
pub fn check(role: Role, command: &str, extra_allows: &[String]) -> Result<(), String> {
    let mut command = command.to_string();
    if role.has_shell_allowlist() {
        if command.contains("$(") || command.contains('`') {
            return Err("command substitution runs commands the allowlist can't see; run each command on its own".into());
        }
        for harmless in HARMLESS_REDIRECTS {
            command = command.replace(harmless, " ");
        }
        if command.contains('>') {
            return Err("this shell reads only; redirect output to /dev/null or nowhere".into());
        }
    }
    for segment in command
        .split(['&', '|', ';', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if policy::decide(role, Action::Shell, segment, extra_allows) == Effect::Deny {
            return Err(format!("`{segment}` isn't on this role's shell allowlist"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_segment_must_be_allowed() {
        assert!(check(Role::Planner, "git log --oneline | head -5", &[]).is_ok());
        assert!(check(Role::Planner, "cd src && ls", &[]).is_ok());
        assert!(check(Role::Planner, "ls && rm -rf src", &[]).is_err());
        assert!(check(Role::Planner, "git status; cargo build", &[]).is_err());
    }

    #[test]
    fn allowlist_roles_refuse_writes_by_redirection() {
        assert!(check(Role::Planner, "echo x > src/main.rs", &[]).is_err());
        assert!(check(Role::Planner, "cat a >> b", &[]).is_err());
        assert!(check(Role::Planner, "git log 2>&1 | head", &[]).is_ok());
        assert!(check(Role::Planner, "ls missing 2>/dev/null", &[]).is_ok());
    }

    #[test]
    fn allowlist_roles_refuse_substitution() {
        assert!(check(Role::Planner, "echo $(rm -rf src)", &[]).is_err());
        assert!(check(Role::Planner, "echo `touch x`", &[]).is_err());
    }

    #[test]
    fn verify_commands_run_for_the_planner() {
        let extras = vec!["cargo test *".to_string()];
        assert!(
            check(
                Role::Planner,
                "cargo test --workspace 2>&1 | tail -20",
                &extras
            )
            .is_ok()
        );
    }

    #[test]
    fn implementers_run_anything_but_history_rewrites() {
        assert!(check(Role::Implementer, "cargo build > build.log", &[]).is_ok());
        assert!(check(Role::Implementer, "cargo test && git push", &[]).is_err());
    }

    #[test]
    fn scouts_have_no_shell() {
        assert!(check(Role::Scout, "ls", &[]).is_err());
    }
}
