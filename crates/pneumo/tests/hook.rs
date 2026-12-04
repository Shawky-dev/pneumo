use std::io::Write;
use std::process::{Command, Stdio};

fn run_hook(stdin: &str) -> (String, bool) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_pneumo"))
        .args(["hook", "pre-tool-use"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    (
        String::from_utf8(output.stdout).unwrap(),
        output.status.success(),
    )
}

fn input(project: &std::path::Path, agent_type: &str, file: &str) -> String {
    serde_json::json!({
        "session_id": "s1",
        "cwd": project,
        "tool_name": "Write",
        "tool_input": { "file_path": project.join(file), "content": "" },
        "agent_type": agent_type,
    })
    .to_string()
}

#[test]
fn denies_a_planner_writing_source() {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir(project.path().join(".git")).unwrap();
    let (stdout, ok) = run_hook(&input(project.path(), "pneumo:planner", "src/main.rs"));
    assert!(ok);
    let decision: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(decision["hookSpecificOutput"]["permissionDecision"], "deny");
}

#[test]
fn says_nothing_when_the_call_passes() {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir(project.path().join(".git")).unwrap();
    let (stdout, ok) = run_hook(&input(project.path(), "general-purpose", "src/main.rs"));
    assert!(ok && stdout.is_empty());
}

#[test]
fn unreadable_input_passes() {
    let (stdout, ok) = run_hook("not json");
    assert!(ok && stdout.is_empty());
}
