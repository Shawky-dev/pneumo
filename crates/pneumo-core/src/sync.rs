//! Committed copies that must stay in step with their single source of truth.

use std::fs;
use std::path::PathBuf;

use serde::Deserialize;

use crate::doc;
use crate::policy::{self, Role};

fn repo_file(relative: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[derive(Debug, PartialEq, Deserialize)]
struct AgentFile {
    model: String,
    permissions: Vec<FileRule>,
}

#[derive(Debug, PartialEq, Deserialize)]
struct FileRule {
    action: String,
    resource: String,
    effect: String,
}

#[test]
fn opencode_agents_carry_the_policy_rules() {
    for role in [Role::Ops, Role::Worker, Role::WorkerStrong] {
        let name = role.opencode_agent().unwrap();
        let text = repo_file(&format!("opencode/agents/{name}.md"));
        let file: AgentFile = serde_norway::from_str(doc::split(&text).0.unwrap()).unwrap();
        let expected: Vec<FileRule> = policy::rules(role)
            .into_iter()
            .map(|rule| FileRule {
                action: rule.action.as_str().into(),
                resource: rule.resource,
                effect: rule.effect.as_str().into(),
            })
            .collect();
        assert_eq!(
            file.permissions, expected,
            "opencode/agents/{name}.md: permissions must be policy::rules(Role::{role:?}), in order"
        );
    }
}

/// The agent files hold the `normal` plan's models, the fallback when
/// Pneumo isn't in the loop.
#[test]
fn opencode_agents_default_to_the_normal_plan() {
    let plans = crate::plans::Plans::load(std::path::Path::new("/nonexistent")).unwrap();
    let normal = crate::plans::resolve(
        &plans,
        &Default::default(),
        Some(crate::model::Pressure::Normal),
        None,
    )
    .unwrap();
    for (name, choice) in normal.choices() {
        let text = repo_file(&format!("opencode/agents/{name}.md"));
        let file: AgentFile = serde_norway::from_str(doc::split(&text).0.unwrap()).unwrap();
        assert_eq!(
            file.model,
            choice.model.to_string(),
            "opencode/agents/{name}.md"
        );
    }
}

#[test]
fn protocol_skill_inlines_protocol_md() {
    let skill = repo_file("plugin/skills/protocol/SKILL.md");
    let body = doc::split(&skill).1.trim_start();
    assert!(
        body == repo_file("PROTOCOL.md"),
        "plugin/skills/protocol/SKILL.md: its body must be PROTOCOL.md, verbatim"
    );
}

#[test]
fn plugin_marketplace_and_crates_share_one_version() {
    let plugin: serde_json::Value =
        serde_json::from_str(&repo_file("plugin/.claude-plugin/plugin.json")).unwrap();
    assert_eq!(plugin["version"], env!("CARGO_PKG_VERSION"));
    let marketplace: serde_json::Value =
        serde_json::from_str(&repo_file(".claude-plugin/marketplace.json")).unwrap();
    assert_eq!(marketplace["name"], "pneumo");
    assert_eq!(marketplace["plugins"][0]["name"], plugin["name"]);
    assert_eq!(marketplace["plugins"][0]["source"], "./plugin");
}
