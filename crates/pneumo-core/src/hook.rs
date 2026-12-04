//! The Claude-side guardrail: `pneumo hook pre-tool-use`.
//!
//! Claude Code runs it before every tool call in sessions where the Pneumo
//! plugin is enabled. It enforces only inside a **planner session**: a session
//! whose main agent is `pneumo:planner`. The first planner call registers the
//! session id, so every other agent in that session — the planner's scouts,
//! implementers and any guest subagent — is held to its role's rules too.
//! Ordinary sessions pass straight through.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use crate::commands::Project;
use crate::config::ProjectConfig;
use crate::doc;
use crate::git;
use crate::glob;
use crate::model::{Mode, Status};
use crate::policy::{self, Action, Effect, Role};
use crate::shell;

/// The fields of Claude Code's PreToolUse input that the hook reads.
#[derive(Debug, Clone, Deserialize)]
pub struct HookInput {
    pub session_id: String,
    pub cwd: PathBuf,
    pub tool_name: String,
    #[serde(default)]
    pub tool_input: Value,
    pub agent_id: Option<String>,
    pub agent_type: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Leave the call to Claude Code's own permissions.
    Pass,
    Deny(String),
}

const STATUS_REASON: &str = "Pneumo: **Status:** lines change through pneumo commands \
    (approve, claim, resolve, ask, retriage), so the tracker stays consistent; new tickets start at needs-triage.";

pub fn pre_tool_use(input: &HookInput) -> Decision {
    let root = git::project_root(&input.cwd);
    let Some(role) = role(input, &root) else {
        return Decision::Pass;
    };
    match input.tool_name.as_str() {
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => edit(role, input, &root),
        "Bash" => bash(role, input, &root),
        _ => Decision::Pass,
    }
}

fn role(input: &HookInput, root: &Path) -> Option<Role> {
    session_role(
        &input.session_id,
        input.agent_id.as_deref(),
        input.agent_type.as_deref(),
        root,
    )
}

/// The role a hook event's agent plays, or `None` outside a planner session.
/// A planner's own event registers its session, so later events from its
/// subagents count as part of it.
pub fn session_role(
    session_id: &str,
    agent_id: Option<&str>,
    agent_type: Option<&str>,
    root: &Path,
) -> Option<Role> {
    let registry = root.join(".pneumo").join("local").join("sessions");
    let marker = valid_session_id(session_id).then(|| registry.join(session_id));
    let named = agent_type.and_then(Role::from_agent_type);
    if named == Some(Role::Planner)
        && agent_id.is_none()
        && let Some(marker) = &marker
    {
        // Best effort: if registration fails, the planner itself is still
        // enforced; only guest subagents would slip through.
        let _ = fs::create_dir_all(&registry).and_then(|()| fs::write(marker, ""));
    }
    named.or_else(|| marker.filter(|m| m.exists()).map(|_| Role::Guest))
}

fn valid_session_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn edit(role: Role, input: &HookInput, root: &Path) -> Decision {
    let Some(path) = ["file_path", "notebook_path"]
        .iter()
        .find_map(|key| input.tool_input.get(key).and_then(Value::as_str))
    else {
        return Decision::Pass;
    };
    let absolute = crate::normalize(&input.cwd.join(path));
    let Ok(relative) = absolute.strip_prefix(root) else {
        return Decision::Deny("Pneumo: edits stay inside the project.".into());
    };
    let relative = relative.to_string_lossy();
    if policy::decide(role, Action::Edit, &relative, &[]) == Effect::Deny {
        return Decision::Deny(edit_reason(role).into());
    }
    if glob::matches(".scratch/*/issues/*", &relative) && !status_unchanged(input, &absolute) {
        return Decision::Deny(STATUS_REASON.into());
    }
    Decision::Pass
}

fn edit_reason(role: Role) -> &'static str {
    match role {
        Role::Planner => {
            "Pneumo planner: you write the tracker (.scratch/<feature>/spec.md and issues/), \
            GLOSSARY.md and docs/adr/. Source changes go into a ticket."
        }
        Role::Implementer => {
            "Pneumo implementer: you write source inside your ticket's touches, and your \
            ticket's report. The tracker, domain docs and tool config belong to the planner and the human."
        }
        _ => "Pneumo: inside a planner session this agent reads only. Changes go into a ticket.",
    }
}

/// The human approves tickets; the planner may run `pneumo approve` only for
/// a spec in yolo mode.
fn planner_approval(command: &str, root: &Path) -> Option<String> {
    let segment = command
        .split(['&', '|', ';', '\n'])
        .map(str::trim)
        .find(|s| s.starts_with("pneumo approve"))?;
    let explicit = segment
        .split_whitespace()
        .skip_while(|w| *w != "--feature")
        .nth(1);
    let project = Project {
        root: root.to_path_buf(),
    };
    let yolo = project
        .feature_slug(explicit)
        .and_then(|slug| project.feature(&slug))
        .is_ok_and(|f| f.spec.is_some_and(|s| s.meta.mode == Mode::Yolo));
    (!yolo).then(|| {
        "Pneumo: the human approves tickets. Ask them to run `pneumo approve`; \
         the planner approves only in mode: yolo."
            .to_string()
    })
}

/// Whether a write to a ticket keeps its `**Status:**` line as it was. A new
/// ticket must start at `needs-triage`.
fn status_unchanged(input: &HookInput, path: &Path) -> bool {
    let tool_input = &input.tool_input;
    let text = |key: &str| tool_input.get(key).and_then(Value::as_str).unwrap_or("");
    match input.tool_name.as_str() {
        "Write" => {
            let new = doc::fields(text("content"), "Status");
            match fs::read_to_string(path) {
                Ok(existing) => doc::fields(&existing, "Status") == new,
                Err(_) => new == [Status::NeedsTriage.as_str()],
            }
        }
        "Edit" => {
            doc::fields(text("old_string"), "Status") == doc::fields(text("new_string"), "Status")
        }
        "MultiEdit" => tool_input
            .get("edits")
            .and_then(Value::as_array)
            .is_none_or(|edits| {
                edits.iter().all(|e| {
                    let side = |key: &str| e.get(key).and_then(Value::as_str).unwrap_or("");
                    doc::fields(side("old_string"), "Status")
                        == doc::fields(side("new_string"), "Status")
                })
            }),
        _ => true,
    }
}

fn bash(role: Role, input: &HookInput, root: &Path) -> Decision {
    let Some(command) = input.tool_input.get("command").and_then(Value::as_str) else {
        return Decision::Pass;
    };
    if role == Role::Planner
        && let Some(reason) = planner_approval(command, root)
    {
        return Decision::Deny(reason);
    }
    let extras = match ProjectConfig::load(root) {
        Ok(config) => config.verify_commands,
        Err(e) => return Decision::Deny(format!("Pneumo: can't read the project config: {e}")),
    };
    match shell::check(role, command, &extras) {
        Ok(()) => Decision::Pass,
        Err(reason) => Decision::Deny(format!("Pneumo: {reason}.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Project {
        dir: tempfile::TempDir,
    }

    impl Project {
        fn new() -> Project {
            let dir = tempfile::tempdir().unwrap();
            fs::create_dir(dir.path().join(".git")).unwrap();
            Project { dir }
        }

        fn root(&self) -> &Path {
            self.dir.path()
        }

        fn call(
            &self,
            agent_type: Option<&str>,
            agent_id: Option<&str>,
            tool: &str,
            tool_input: Value,
        ) -> Decision {
            pre_tool_use(&HookInput {
                session_id: "s1".into(),
                cwd: self.root().to_path_buf(),
                tool_name: tool.into(),
                tool_input,
                agent_id: agent_id.map(Into::into),
                agent_type: agent_type.map(Into::into),
            })
        }

        fn planner(&self, tool: &str, tool_input: Value) -> Decision {
            self.call(Some("pneumo:planner"), None, tool, tool_input)
        }

        fn path(&self, rel: &str) -> String {
            self.root().join(rel).to_string_lossy().into_owned()
        }
    }

    fn denied(d: &Decision) -> bool {
        matches!(d, Decision::Deny(_))
    }

    #[test]
    fn ordinary_sessions_pass_through() {
        let p = Project::new();
        let d = p.call(
            None,
            None,
            "Write",
            json!({"file_path": p.path("src/main.rs"), "content": ""}),
        );
        assert_eq!(d, Decision::Pass);
    }

    #[test]
    fn planner_writes_tickets_but_not_source() {
        let p = Project::new();
        let ticket = json!({"file_path": p.path(".scratch/f/issues/01-a.md"), "content": "**Status:** needs-triage\n"});
        assert_eq!(p.planner("Write", ticket), Decision::Pass);
        let source = json!({"file_path": p.path("src/main.rs"), "content": ""});
        assert!(denied(&p.planner("Write", source)));
    }

    #[test]
    fn paths_outside_the_project_are_refused() {
        let p = Project::new();
        let escape = json!({"file_path": p.path(".scratch/../../elsewhere.md"), "content": ""});
        assert!(denied(&p.planner("Write", escape)));
    }

    #[test]
    fn new_tickets_start_at_needs_triage() {
        let p = Project::new();
        let ready = json!({"file_path": p.path(".scratch/f/issues/01-a.md"), "content": "**Status:** ready-for-agent\n"});
        assert!(denied(&p.planner("Write", ready)));
    }

    #[test]
    fn status_lines_are_left_to_pneumo() {
        let p = Project::new();
        let path = p.path(".scratch/f/issues/01-a.md");
        fs::create_dir_all(p.root().join(".scratch/f/issues")).unwrap();
        fs::write(&path, "# 01: A\n\n**Status:** needs-triage\n").unwrap();

        let flip = json!({"file_path": path, "old_string": "**Status:** needs-triage", "new_string": "**Status:** ready-for-agent"});
        assert!(denied(&p.planner("Edit", flip)));
        let prose =
            json!({"file_path": path, "old_string": "# 01: A", "new_string": "# 01: Login"});
        assert_eq!(p.planner("Edit", prose), Decision::Pass);
        let rewrite = json!({"file_path": path, "content": "# 01: A\n\n**Status:** resolved\n"});
        assert!(denied(&p.planner("Write", rewrite)));
    }

    #[test]
    fn subagents_in_a_planner_session_follow_their_role() {
        let p = Project::new();
        p.planner("Bash", json!({"command": "git status"}));
        let source = json!({"file_path": p.path("src/lib.rs"), "content": ""});
        assert!(denied(&p.call(
            Some("general-purpose"),
            Some("a1"),
            "Write",
            source.clone()
        )));
        assert_eq!(
            p.call(Some("pneumo:implementer"), Some("a2"), "Write", source),
            Decision::Pass
        );
    }

    #[test]
    fn planner_shell_uses_project_verify_commands() {
        let p = Project::new();
        let test = json!({"command": "cargo test --workspace"});
        assert!(denied(&p.planner("Bash", test.clone())));
        fs::create_dir_all(p.root().join(".pneumo")).unwrap();
        fs::write(
            ProjectConfig::path(p.root()),
            "verify_commands = [\"cargo test *\"]\n",
        )
        .unwrap();
        assert_eq!(p.planner("Bash", test), Decision::Pass);
    }

    #[test]
    fn planner_approves_only_in_yolo() {
        let p = Project::new();
        let approve = json!({"command": "pneumo approve --feature auth"});
        assert!(denied(&p.planner("Bash", approve.clone())));
        fs::create_dir_all(p.root().join(".scratch/auth")).unwrap();
        fs::write(
            p.root().join(".scratch/auth/spec.md"),
            "---\nprotocol: 1\nfeature: auth\nmode: yolo\nverification: x\n---\n",
        )
        .unwrap();
        assert_eq!(p.planner("Bash", approve), Decision::Pass);
    }

    #[test]
    fn other_tools_pass() {
        let p = Project::new();
        assert_eq!(
            p.planner("Read", json!({"file_path": p.path("src/main.rs")})),
            Decision::Pass
        );
    }
}
