//! Claude Code exposes plan usage only to its status-line command. Record that
//! snapshot in the feature worktree so the view can read it without touching
//! the user's status line.

use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ClaudeUsage {
    pub cost: Option<f64>,
    pub five_hour: Option<UsageWindow>,
    pub seven_day: Option<UsageWindow>,
    pub measured_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct UsageWindow {
    pub used_percentage: f64,
    pub resets_at: Option<i64>,
}

pub fn path(root: &Path) -> std::path::PathBuf {
    root.join(".pneumo").join("local").join("claude-usage.json")
}

pub fn read(root: &Path) -> Option<ClaudeUsage> {
    fs::read_to_string(path(root))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
}

/// Parses the status-line JSON from stdin. Missing rate limits are normal:
/// Claude Code omits them before the first response and for API-key sessions.
pub fn record_statusline(input: &str, root: &Path) -> Result<(), String> {
    let value: serde_json::Value =
        serde_json::from_str(input).map_err(|e| format!("status line JSON: {e}"))?;
    let window = |name: &str| {
        let at = |field: &str| {
            value
                .pointer(&format!("/rate_limits/{name}/{field}"))
                .and_then(serde_json::Value::as_f64)
        };
        at("used_percentage").map(|used_percentage| UsageWindow {
            used_percentage,
            resets_at: at("resets_at").map(|seconds| seconds as i64),
        })
    };
    let snapshot = ClaudeUsage {
        cost: value
            .pointer("/cost/total_cost_usd")
            .and_then(serde_json::Value::as_f64),
        five_hour: window("five_hour"),
        seven_day: window("seven_day"),
        measured_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_secs() as i64),
    };
    let path = path(root);
    fs::create_dir_all(path.parent().unwrap_or(root)).map_err(|e| e.to_string())?;
    fs::write(
        &path,
        serde_json::to_vec(&snapshot).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_cost_and_both_windows() {
        let root = tempfile::tempdir().unwrap();
        record_statusline(
            r#"{
                "cost": {"total_cost_usd": 1.25},
                "rate_limits": {
                    "five_hour": {"used_percentage": 42, "resets_at": 100},
                    "seven_day": {"used_percentage": 17, "resets_at": 200}
                }
            }"#,
            root.path(),
        )
        .unwrap();
        let usage = read(root.path()).unwrap();
        assert_eq!(usage.cost, Some(1.25));
        assert_eq!(usage.five_hour.unwrap().used_percentage, 42.0);
        assert_eq!(usage.seven_day.unwrap().resets_at, Some(200));
    }

    #[test]
    fn missing_limits_still_records_cost() {
        let root = tempfile::tempdir().unwrap();
        record_statusline(r#"{"cost":{"total_cost_usd":0.5}}"#, root.path()).unwrap();
        let usage = read(root.path()).unwrap();
        assert_eq!(usage.cost, Some(0.5));
        assert!(usage.five_hour.is_none() && usage.seven_day.is_none());
    }
}
