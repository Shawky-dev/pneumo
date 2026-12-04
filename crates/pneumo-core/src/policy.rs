//! Who may write where and run what: the single source of truth for every
//! Pneumo role. The Claude-side hook evaluates these rules directly; the
//! opencode agents' `permissions` are these rules, written out (a test keeps
//! the committed agent files in step).
//!
//! Semantics are opencode's: rules are ordered, the last match wins, and
//! anything no rule matches is allowed.

use crate::glob;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Opus upstairs.
    Planner,
    /// Haiku, reading for the planner.
    Scout,
    /// Sonnet, implementing an upstairs ticket.
    Implementer,
    /// Any other agent inside a planner session: reads only.
    Guest,
    Ops,
    Worker,
    WorkerStrong,
}

impl Role {
    /// The role for a Claude Code `agent_type`, e.g. `pneumo:planner`.
    pub fn from_agent_type(agent_type: &str) -> Option<Role> {
        match agent_type {
            "pneumo:planner" => Some(Role::Planner),
            "pneumo:scout" => Some(Role::Scout),
            "pneumo:implementer" => Some(Role::Implementer),
            _ => None,
        }
    }

    /// The opencode agent name, for roles that live on the floor.
    pub fn opencode_agent(self) -> Option<&'static str> {
        match self {
            Role::Ops => Some("ops"),
            Role::Worker => Some("worker"),
            Role::WorkerStrong => Some("worker-strong"),
            _ => None,
        }
    }

    /// Roles whose shell is an allowlist, so redirection and command
    /// substitution are refused before any rule is consulted.
    pub fn has_shell_allowlist(self) -> bool {
        matches!(self, Role::Planner | Role::Guest | Role::Scout | Role::Ops)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Edit,
    Shell,
    Subagent,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Action::Edit => "edit",
            Action::Shell => "shell",
            Action::Subagent => "subagent",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Allow,
    Deny,
}

impl Effect {
    pub fn as_str(self) -> &'static str {
        match self {
            Effect::Allow => "allow",
            Effect::Deny => "deny",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub action: Action,
    pub resource: String,
    pub effect: Effect,
}

/// The tracker, domain docs and tool config: written by the planner, the
/// human and `pneumo`, never by implementers.
const PROTECTED: &[&str] = &[
    ".scratch/*",
    "GLOSSARY.md",
    "GLOSSARY-MAP.md",
    "*/GLOSSARY.md",
    "docs/adr/*",
    "*/docs/adr/*",
    ".opencode/*",
    ".claude/*",
    ".pneumo/*",
];

/// The planner's writes: the feature spec, tickets, and domain docs.
const PLANNER_WRITES: &[&str] = &[
    ".scratch/*/spec.md",
    ".scratch/*/issues/*",
    "GLOSSARY.md",
    "GLOSSARY-MAP.md",
    "*/GLOSSARY.md",
    "docs/adr/*",
    "*/docs/adr/*",
];

/// Shell commands that only read.
const READ_ONLY_SHELL: &[&str] = &[
    "cd *",
    "pwd",
    "ls *",
    "cat *",
    "head *",
    "tail *",
    "wc *",
    "grep *",
    "rg *",
    "find *",
    "tree *",
    "file *",
    "stat *",
    "du *",
    "diff *",
    "echo *",
    "sort *",
    "uniq *",
    "cut *",
    "jq *",
    "which *",
    "git status *",
    "git diff *",
    "git log *",
    "git show *",
    "git merge-base *",
    "git rev-parse *",
    "git ls-files *",
    "git blame *",
    "git grep *",
    "git branch --show-current",
];

/// Flags that turn a read-only command into one that writes or executes.
const READ_ONLY_EXCEPTIONS: &[&str] = &[
    "find *-exec*",
    "find *-ok*",
    "find *-delete*",
    "find *-fprint*",
    "git *--output*",
];

const PLANNER_PNEUMO: &[&str] = &[
    "pneumo wait *",
    "pneumo retriage *",
    "pneumo approve *",
    "pneumo status *",
];

/// Ops reads history and moves tickets; `pneumo land` makes its only commits.
const OPS_SHELL: &[&str] = &[
    "git status *",
    "git diff *",
    "git log *",
    "git show *",
    "pneumo status *",
    "pneumo claim *",
    "pneumo land *",
    "pneumo ask *",
];

/// Pneumo commands that belong to the human (and the planner): approval,
/// inbox routing and floor restarts. Builders never route their own work.
const HUMAN_PNEUMO: &[&str] = &[
    "pneumo approve *",
    "pneumo answer *",
    "pneumo forward *",
    "pneumo retriage *",
    "pneumo resume *",
];

/// History belongs to whoever claimed the ticket.
const HISTORY_REWRITES: &[&str] = &[
    "git push *",
    "git reset *",
    "git checkout *",
    "git rebase *",
    "git stash *",
];

/// The ordered rules for `role`.
pub fn rules(role: Role) -> Vec<Rule> {
    let mut b = Rules::default();
    match role {
        Role::Planner => {
            b.add(Action::Edit, &["*"], Effect::Deny);
            b.add(Action::Edit, PLANNER_WRITES, Effect::Allow);
            b.add(Action::Shell, &["*"], Effect::Deny);
            b.add(Action::Shell, READ_ONLY_SHELL, Effect::Allow);
            b.add(Action::Shell, PLANNER_PNEUMO, Effect::Allow);
            b.add(Action::Shell, READ_ONLY_EXCEPTIONS, Effect::Deny);
        }
        Role::Guest => {
            b.add(Action::Edit, &["*"], Effect::Deny);
            b.add(Action::Shell, &["*"], Effect::Deny);
            b.add(Action::Shell, READ_ONLY_SHELL, Effect::Allow);
            b.add(Action::Shell, READ_ONLY_EXCEPTIONS, Effect::Deny);
        }
        Role::Scout => {
            b.add(Action::Edit, &["*"], Effect::Deny);
            b.add(Action::Shell, &["*"], Effect::Deny);
        }
        Role::Implementer => {
            b.add(Action::Edit, &["*"], Effect::Allow);
            b.add(Action::Edit, PROTECTED, Effect::Deny);
            b.add(Action::Edit, &[".scratch/*/reports/*"], Effect::Allow);
            b.add(Action::Shell, &["*"], Effect::Allow);
            b.add(Action::Shell, HISTORY_REWRITES, Effect::Deny);
            b.add(Action::Shell, HUMAN_PNEUMO, Effect::Deny);
        }
        Role::Ops => {
            b.add(Action::Edit, &["*"], Effect::Deny);
            b.add(
                Action::Edit,
                &[".scratch/*/reports/*", ".scratch/*/inbox/*"],
                Effect::Allow,
            );
            b.add(Action::Shell, &["*"], Effect::Deny);
            b.add(Action::Shell, OPS_SHELL, Effect::Allow);
            b.add(Action::Subagent, &["*"], Effect::Deny);
            b.add(
                Action::Subagent,
                &["worker", "worker-strong"],
                Effect::Allow,
            );
        }
        Role::Worker | Role::WorkerStrong => {
            b.add(Action::Edit, &["*"], Effect::Allow);
            b.add(Action::Edit, PROTECTED, Effect::Deny);
            b.add(Action::Shell, &["*"], Effect::Allow);
            b.add(Action::Shell, &["git commit *"], Effect::Deny);
            b.add(Action::Shell, HISTORY_REWRITES, Effect::Deny);
            b.add(Action::Shell, &["pneumo *"], Effect::Deny);
            b.add(Action::Subagent, &["*"], Effect::Deny);
        }
    }
    b.0
}

/// Evaluates `subject` (a project-relative path, a shell command, or an agent
/// name) against `role`'s rules plus `extra_allows`, which come after them —
/// the project's verify commands.
pub fn decide(role: Role, action: Action, subject: &str, extra_allows: &[String]) -> Effect {
    let rules = rules(role);
    let extras = extra_allows.iter().map(|resource| Rule {
        action,
        resource: resource.clone(),
        effect: Effect::Allow,
    });
    rules
        .into_iter()
        .chain(extras)
        .rfind(|rule| rule.action == action && rule_matches(action, &rule.resource, subject))
        .map_or(Effect::Allow, |rule| rule.effect)
}

/// opencode's shell rule: a pattern ending in ` *` also matches the bare
/// command, so `git status *` matches `git status`.
fn rule_matches(action: Action, resource: &str, subject: &str) -> bool {
    glob::matches(resource, subject)
        || (action == Action::Shell && resource.strip_suffix(" *") == Some(subject))
}

#[derive(Default)]
struct Rules(Vec<Rule>);

impl Rules {
    fn add(&mut self, action: Action, resources: &[&str], effect: Effect) {
        self.0.extend(resources.iter().map(|r| Rule {
            action,
            resource: r.to_string(),
            effect,
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Effect::{Allow, Deny};

    fn edit(role: Role, path: &str) -> Effect {
        decide(role, Action::Edit, path, &[])
    }

    #[test]
    fn planner_writes_the_tracker_and_domain_docs() {
        for path in [
            ".scratch/auth/spec.md",
            ".scratch/auth/issues/01-login.md",
            "GLOSSARY.md",
            "src/billing/GLOSSARY.md",
            "docs/adr/0001-x.md",
        ] {
            assert_eq!(edit(Role::Planner, path), Allow, "{path}");
        }
    }

    #[test]
    fn planner_leaves_source_reports_and_inbox_alone() {
        for path in [
            "src/main.rs",
            ".scratch/auth/reports/01-login.md",
            ".scratch/auth/inbox/001.md",
            ".claude/settings.json",
            ".pneumo/config.toml",
        ] {
            assert_eq!(edit(Role::Planner, path), Deny, "{path}");
        }
    }

    #[test]
    fn implementer_writes_source_and_reports() {
        assert_eq!(edit(Role::Implementer, "src/auth/login.rs"), Allow);
        assert_eq!(
            edit(Role::Implementer, ".scratch/auth/reports/01-login.md"),
            Allow
        );
        assert_eq!(
            edit(Role::Implementer, ".scratch/auth/issues/01-login.md"),
            Deny
        );
        assert_eq!(edit(Role::Implementer, ".scratch/auth/spec.md"), Deny);
        assert_eq!(edit(Role::Implementer, "docs/adr/0002.md"), Deny);
    }

    #[test]
    fn readers_write_nothing() {
        assert_eq!(edit(Role::Scout, "src/main.rs"), Deny);
        assert_eq!(edit(Role::Guest, ".scratch/auth/spec.md"), Deny);
    }

    #[test]
    fn shell_patterns_match_the_bare_command() {
        assert_eq!(
            decide(Role::Planner, Action::Shell, "git status", &[]),
            Allow
        );
        assert_eq!(
            decide(Role::Planner, Action::Shell, "git status --short", &[]),
            Allow
        );
        assert_eq!(
            decide(Role::Planner, Action::Shell, "git commit -m x", &[]),
            Deny
        );
    }

    #[test]
    fn read_only_exceptions_beat_the_allowlist() {
        assert_eq!(
            decide(Role::Planner, Action::Shell, "find . -name x", &[]),
            Allow
        );
        assert_eq!(
            decide(Role::Planner, Action::Shell, "find . -name x -delete", &[]),
            Deny
        );
        assert_eq!(
            decide(Role::Planner, Action::Shell, "git diff --output=x", &[]),
            Deny
        );
    }

    #[test]
    fn verify_commands_extend_the_allowlist() {
        let extras = vec!["cargo test *".to_string()];
        assert_eq!(
            decide(Role::Planner, Action::Shell, "cargo test -p core", &[]),
            Deny
        );
        assert_eq!(
            decide(Role::Planner, Action::Shell, "cargo test -p core", &extras),
            Allow
        );
    }

    #[test]
    fn workers_never_commit_but_implementers_do() {
        assert_eq!(
            decide(Role::Worker, Action::Shell, "git commit -m x", &[]),
            Deny
        );
        assert_eq!(
            decide(Role::Implementer, Action::Shell, "git commit -m x", &[]),
            Allow
        );
        assert_eq!(
            decide(Role::Implementer, Action::Shell, "git push", &[]),
            Deny
        );
    }

    #[test]
    fn builders_never_approve_or_route_their_own_work() {
        for command in [
            "pneumo approve",
            "pneumo answer q1 yes",
            "pneumo forward q1",
        ] {
            assert_eq!(
                decide(Role::Worker, Action::Shell, command, &[]),
                Deny,
                "{command}"
            );
            assert_eq!(
                decide(Role::Implementer, Action::Shell, command, &[]),
                Deny,
                "{command}"
            );
        }
        assert_eq!(
            decide(Role::Worker, Action::Shell, "pneumo claim 01", &[]),
            Deny
        );
        assert_eq!(
            decide(Role::Implementer, Action::Shell, "pneumo claim 01", &[]),
            Allow
        );
        assert_eq!(
            decide(
                Role::Implementer,
                Action::Shell,
                "pneumo resolve 01 --commit a",
                &[]
            ),
            Allow
        );
    }
}
