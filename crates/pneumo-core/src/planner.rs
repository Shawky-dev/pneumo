//! The planner's conversation, mirrored for the view.
//!
//! The planner runs in the human's terminal. Claude Code hooks
//! (`pneumo hook planner-event`) append one line per prompt, tool call, reply
//! and permission prompt to `.pneumo/local/planner.jsonl` in the feature's
//! worktree, and the view reads the tail. Hooks rather than Claude's own
//! transcript, because the transcript format is internal to Claude Code.

use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::git;
use crate::hook::{self, HookInput};
use crate::policy::Role;

/// Entries the view shows; older ones stay in the file.
const SHOWN: usize = 200;
/// How much of the file's end is read to find them.
const TAIL_BYTES: u64 = 512 * 1024;

/// One line of the planner's timeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct PlannerEntry {
    /// Milliseconds since the epoch.
    pub at: i64,
    /// `you`, `planner`, `tool` or `waiting`.
    pub kind: String,
    /// `planner`, or the subagent that made a tool call, such as `scout`.
    pub who: String,
    pub text: String,
    /// A tool's trimmed output or error, shown when the row is opened.
    pub detail: Option<String>,
    pub failed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct PlannerView {
    /// `absent` (nothing recorded), `working`, `idle` (your turn) or
    /// `needs-you` (a permission prompt is waiting in the terminal).
    pub state: String,
    /// When the state began.
    pub since: Option<i64>,
    /// Oldest first.
    pub entries: Vec<PlannerEntry>,
}

pub fn path(root: &Path) -> PathBuf {
    root.join(".pneumo").join("local").join("planner.jsonl")
}

/// Records one Claude Code hook event, if it comes from a planner session.
/// Never fails loudly: a mirror must not get in the planner's way.
pub fn record(event: &Value) {
    let str_at = |key: &str| event.get(key).and_then(Value::as_str);
    let (Some(session), Some(cwd)) = (str_at("session_id"), str_at("cwd")) else {
        return;
    };
    let root = git::project_root(Path::new(cwd));
    let agent_id = str_at("agent_id");
    let Some(role) = hook::session_role(session, agent_id, str_at("agent_type"), &root) else {
        return;
    };
    let who = who(role, agent_id, str_at("agent_type"));
    let main = agent_id.is_none();
    let entry = match str_at("hook_event_name") {
        Some("UserPromptSubmit") if main => entry(
            "you",
            &who,
            clip_text(str_at("prompt").unwrap_or(""), 4000),
            None,
            false,
        ),
        Some("PostToolUse") => entry(
            "tool",
            &who,
            describe(event, &root),
            output(event.get("tool_response")),
            false,
        ),
        Some("PostToolUseFailure") => entry(
            "tool",
            &who,
            describe(event, &root),
            str_at("error").map(|e| clip_text(e, 600)),
            true,
        ),
        Some("Stop") if main => entry(
            "planner",
            &who,
            clip_text(str_at("last_assistant_message").unwrap_or(""), 12000),
            None,
            false,
        ),
        Some("Notification") if str_at("notification_type") == Some("permission_prompt") => entry(
            "waiting",
            &who,
            str_at("message").unwrap_or("waiting for you").to_string(),
            None,
            false,
        ),
        _ => return,
    };
    append(&root, &entry);
}

/// Records a tool call the guard refused: Claude Code fires no PostToolUse
/// for it, so the timeline would otherwise never show it.
pub fn record_denial(input: &HookInput, reason: &str) {
    let root = git::project_root(&input.cwd);
    let Some(role) = hook::session_role(
        &input.session_id,
        input.agent_id.as_deref(),
        input.agent_type.as_deref(),
        &root,
    ) else {
        return;
    };
    let event = serde_json::json!({"tool_name": input.tool_name, "tool_input": input.tool_input});
    let entry = entry(
        "tool",
        &who(role, input.agent_id.as_deref(), input.agent_type.as_deref()),
        describe(&event, &root),
        Some(format!("blocked: {reason}")),
        true,
    );
    append(&root, &entry);
}

/// The planner's latest entries and what it is doing now.
pub fn view(root: &Path) -> PlannerView {
    let entries = tail(&path(root));
    let (state, since) = match entries.last() {
        None => ("absent", None),
        Some(last) => (
            match last.kind.as_str() {
                "planner" => "idle",
                "waiting" => "needs-you",
                _ => "working",
            },
            Some(last.at),
        ),
    };
    PlannerView {
        state: state.into(),
        since,
        entries,
    }
}

fn tail(path: &Path) -> Vec<PlannerEntry> {
    let Ok(mut file) = fs::File::open(path) else {
        return Vec::new();
    };
    let len = file.metadata().map_or(0, |m| m.len());
    let start = len.saturating_sub(TAIL_BYTES);
    let mut text = String::new();
    if file.seek(SeekFrom::Start(start)).is_err() || file.read_to_string(&mut text).is_err() {
        return Vec::new();
    }
    let lines = text.lines().skip(usize::from(start > 0));
    let mut entries: Vec<PlannerEntry> =
        lines.filter_map(|l| serde_json::from_str(l).ok()).collect();
    let skip = entries.len().saturating_sub(SHOWN);
    entries.drain(..skip);
    entries
}

fn append(root: &Path, entry: &PlannerEntry) {
    let path = path(root);
    let Some(dir) = path.parent() else { return };
    let Ok(mut line) = serde_json::to_string(entry) else {
        return;
    };
    line.push('\n');
    let _ = fs::create_dir_all(dir).and_then(|()| {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?
            .write_all(line.as_bytes())
    });
}

fn entry(
    kind: &str,
    who: &str,
    text: String,
    detail: Option<String>,
    failed: bool,
) -> PlannerEntry {
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    PlannerEntry {
        at,
        kind: kind.into(),
        who: who.into(),
        text,
        detail,
        failed,
    }
}

fn who(role: Role, agent_id: Option<&str>, agent_type: Option<&str>) -> String {
    match (role, agent_id) {
        (Role::Planner, None) => "planner".into(),
        _ => agent_type
            .map(|t| t.trim_start_matches("pneumo:"))
            .filter(|t| !t.is_empty())
            .unwrap_or("subagent")
            .to_string(),
    }
}

/// A tool call as one short line: `read src/lib.rs`, `$ cargo test`.
fn describe(event: &Value, root: &Path) -> String {
    let name = event
        .get("tool_name")
        .and_then(Value::as_str)
        .unwrap_or("tool");
    let input = |key: &str| {
        event
            .pointer(&format!("/tool_input/{key}"))
            .and_then(Value::as_str)
            .unwrap_or("")
    };
    let prefix = format!("{}/", root.display());
    let rel = |p: &str| p.strip_prefix(&prefix).unwrap_or(p).to_string();
    match name {
        "Read" => format!("read {}", rel(input("file_path"))),
        "Write" | "Edit" | "MultiEdit" => format!("edit {}", rel(input("file_path"))),
        "NotebookEdit" => format!("edit {}", rel(input("notebook_path"))),
        "Bash" => format!(
            "$ {}",
            clip_line(&input("command").replace(&prefix, ""), 120)
        ),
        "Grep" => format!("search {}", clip_line(input("pattern"), 80)),
        "Glob" => format!("find {}", clip_line(input("pattern"), 80)),
        "Agent" | "Task" => format!(
            "dispatch {} · {}",
            input("subagent_type").trim_start_matches("pneumo:"),
            clip_line(input("description"), 60)
        ),
        "Skill" => format!("skill {}", input("skill")),
        "WebFetch" => format!("fetch {}", input("url")),
        "WebSearch" => format!("search the web: {}", clip_line(input("query"), 80)),
        "TodoWrite" => "update the todo list".into(),
        "AskUserQuestion" => "ask you a question".into(),
        other => other.to_string(),
    }
}

/// A tool response's text, trimmed to its end, where the result usually is.
fn output(response: Option<&Value>) -> Option<String> {
    let response = response?;
    let text = match response {
        Value::String(s) => s.clone(),
        Value::Object(o) => {
            let field = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or("");
            let out = [field("stdout"), field("stderr")].join("\n");
            if out.trim().is_empty() {
                return None;
            }
            out
        }
        _ => return None,
    };
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let count = text.chars().count();
    Some(if count > 600 {
        format!("…{}", text.chars().skip(count - 600).collect::<String>())
    } else {
        text.to_string()
    })
}

fn clip_line(text: &str, max: usize) -> String {
    let line = text
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim();
    clip_text(line, max)
}

fn clip_text(text: &str, max: usize) -> String {
    if text.chars().count() > max {
        format!("{}…", text.chars().take(max).collect::<String>())
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn event(root: &Path, name: &str, extra: Value) -> Value {
        let mut e = json!({
            "session_id": "s1",
            "cwd": root.display().to_string(),
            "agent_type": "pneumo:planner",
            "hook_event_name": name,
        });
        for (k, v) in extra.as_object().unwrap() {
            e[k] = v.clone();
        }
        e
    }

    #[test]
    fn planner_events_become_a_timeline() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join(".git")).unwrap();
        assert_eq!(view(root).state, "absent");

        record(&event(
            root,
            "UserPromptSubmit",
            json!({"prompt": "add discounts"}),
        ));
        assert_eq!(view(root).state, "working");
        record(&event(
            root,
            "PostToolUse",
            json!({"tool_name": "Read",
                   "tool_input": {"file_path": format!("{}/src/cart.ts", root.display())},
                   "tool_response": {"type": "text"}}),
        ));
        record(&event(
            root,
            "PostToolUse",
            json!({"agent_id": "a1", "agent_type": "pneumo:scout", "tool_name": "Bash",
                   "tool_input": {"command": "bun test"},
                   "tool_response": {"stdout": "3 pass", "stderr": ""}}),
        ));
        record(&event(
            root,
            "Stop",
            json!({"last_assistant_message": "Two questions."}),
        ));

        let planner = view(root);
        assert_eq!(planner.state, "idle");
        let rows: Vec<(&str, &str, &str)> = planner
            .entries
            .iter()
            .map(|e| (e.kind.as_str(), e.who.as_str(), e.text.as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                ("you", "planner", "add discounts"),
                ("tool", "planner", "read src/cart.ts"),
                ("tool", "scout", "$ bun test"),
                ("planner", "planner", "Two questions."),
            ]
        );
        assert_eq!(planner.entries[2].detail.as_deref(), Some("3 pass"));

        record(&event(
            root,
            "Notification",
            json!({"notification_type": "permission_prompt", "message": "Claude needs your permission to use Bash"}),
        ));
        assert_eq!(view(root).state, "needs-you");
    }

    #[test]
    fn other_sessions_are_not_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join(".git")).unwrap();
        let mut e = event(root, "UserPromptSubmit", json!({"prompt": "hi"}));
        e["agent_type"] = Value::Null;
        record(&e);
        assert!(!path(root).exists());
    }
}
