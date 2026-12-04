//! The view's read model and event stream. Front ends render these values and
//! never read tracker files themselves.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvError};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::commands::{self, Error, Floor, Project};
use crate::feature::Feature;
use crate::model::Pressure;
use crate::opencode::{Client, SessionInfo};
use crate::plans::Resolved;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Dashboard {
    pub feature: String,
    pub phase: String,
    pub mode: String,
    pub pressure: String,
    pub verdict: String,
    pub verification: Option<String>,
    pub tickets: Vec<TicketView>,
    pub frontier: Vec<u32>,
    pub inbox: Vec<InboxView>,
    pub floor: FloorView,
    pub usage: UsageView,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct UsageView {
    pub claude: ProviderUsage,
    pub opencode: ProviderUsage,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct ProviderUsage {
    pub cost: Option<f64>,
    pub windows: Vec<UsageWindowView>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct UsageWindowView {
    pub label: String,
    pub used_percentage: f64,
    pub resets_at: Option<i64>,
    pub limited: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct TicketView {
    pub number: u32,
    pub slug: String,
    pub title: String,
    pub status: String,
    pub route: String,
    pub tier: String,
    pub blocked_by: Vec<u32>,
    pub touches: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct InboxView {
    pub id: String,
    pub ticket: String,
    pub kind: String,
    pub suggested_tier: u8,
    pub status: String,
    pub question: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct FloorView {
    pub status: String,
    pub detail: Option<String>,
    pub ops: Option<SessionView>,
    pub workers: Vec<SessionView>,
    pub off_plan: Vec<String>,
    pub cost: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct SessionView {
    pub id: String,
    pub title: String,
    pub agent: String,
    pub model: Option<String>,
    pub state: String,
    pub cost: f64,
    pub outcome: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct LogView {
    pub session: String,
    pub seq: Option<u64>,
    pub kind: String,
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct EventView {
    pub kind: String,
    pub dashboard: Option<Dashboard>,
    pub log: Option<LogView>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ApproveRequest {
    pub tickets: Vec<u32>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct TicketRequest {
    pub ticket: u32,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct AnswerRequest {
    pub inbox: String,
    pub text: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct InboxRequest {
    pub inbox: String,
}

#[derive(Debug, Clone, Serialize, TS)]
pub struct ActionReply {
    pub message: String,
    pub approved: Vec<u32>,
    pub session: Option<String>,
}

/// A live snapshot stream. Dropping it stops the polling thread.
pub struct Subscription {
    receiver: Receiver<EventView>,
    stop: Arc<AtomicBool>,
}

impl Subscription {
    pub fn recv(&self) -> Result<EventView, RecvError> {
        self.receiver.recv()
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn dashboard(
    project: &Project,
    slug: &str,
    pressure: Option<Pressure>,
) -> Result<Dashboard, Error> {
    let feature = project.feature(slug)?;
    let resolved = commands::plan(project, Some(slug), pressure).ok();
    let spec = feature.spec.as_ref();
    let phase = phase(&feature);
    let tickets = feature
        .tickets
        .iter()
        .map(|t| TicketView {
            number: t.number,
            slug: t.slug.clone(),
            title: heading(&t.path),
            status: t.status.as_str().into(),
            route: t.meta.route.as_str().into(),
            tier: t.meta.tier.as_str().into(),
            blocked_by: t.blocked_by.clone(),
            touches: t.meta.touches.clone(),
        })
        .collect();
    let inbox = feature
        .inbox
        .iter()
        .map(|item| InboxView {
            id: item
                .path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            ticket: item.meta.ticket.clone(),
            kind: item.meta.kind.as_str().into(),
            suggested_tier: item.meta.suggested_tier,
            status: item.meta.status.as_str().into(),
            question: heading(&item.path),
        })
        .collect();
    let floor = floor_view(project, slug, resolved.as_ref());
    let usage = usage_view(project, floor.cost);
    Ok(Dashboard {
        feature: slug.into(),
        phase: phase.into(),
        mode: spec.map_or("normal", |s| s.meta.mode.as_str()).into(),
        pressure: resolved
            .as_ref()
            .map_or_else(
                || {
                    spec.and_then(|s| s.meta.pressure)
                        .map_or("normal", Pressure::as_str)
                },
                |p| p.pressure.as_str(),
            )
            .into(),
        verdict: spec.map_or("pending", |s| s.meta.verdict.as_str()).into(),
        verification: spec.map(|s| s.meta.verification.clone()),
        tickets,
        frontier: feature.frontier().iter().map(|t| t.number).collect(),
        inbox,
        floor,
        usage,
    })
}

fn usage_view(project: &Project, opencode_cost: f64) -> UsageView {
    let claude = match crate::usage::read(&project.root) {
        Some(usage) => ProviderUsage {
            cost: usage.cost,
            windows: [
                usage.five_hour.map(|window| ("5h", window)),
                usage.seven_day.map(|window| ("weekly", window)),
            ]
            .into_iter()
            .flatten()
            .map(|(label, window)| UsageWindowView {
                label: label.into(),
                used_percentage: window.used_percentage,
                resets_at: window.resets_at,
                limited: false,
            })
            .collect(),
            detail: None,
        },
        None => ProviderUsage {
            cost: None,
            windows: Vec::new(),
            detail: Some("run a Pneumo planner session to record Claude usage".into()),
        },
    };
    let opencode = match Client::connect().and_then(|client| client.usage_limits()) {
        Ok(limits) => ProviderUsage {
            cost: Some(opencode_cost),
            windows: limits.go.map_or_else(Vec::new, |go| {
                [
                    ("5h", go.rolling),
                    ("weekly", go.weekly),
                    ("monthly", go.monthly),
                ]
                .into_iter()
                .map(|(label, window)| UsageWindowView {
                    label: label.into(),
                    used_percentage: window.percent,
                    resets_at: Some(window.resets_at / 1000),
                    limited: window.limited,
                })
                .collect()
            }),
            detail: None,
        },
        Err(e) => ProviderUsage {
            cost: Some(opencode_cost),
            windows: Vec::new(),
            detail: Some(e.to_string()),
        },
    };
    UsageView { claude, opencode }
}

fn phase(feature: &Feature) -> &'static str {
    if feature.spec.is_none() || feature.tickets.is_empty() {
        "planning"
    } else if feature.tickets.iter().all(|t| t.status.is_closed()) {
        "review"
    } else {
        "implementing"
    }
}

fn floor_view(project: &Project, slug: &str, resolved: Option<&Resolved>) -> FloorView {
    let empty = |status: &str, detail: Option<String>| FloorView {
        status: status.into(),
        detail,
        ops: None,
        workers: Vec::new(),
        off_plan: Vec::new(),
        cost: 0.0,
    };
    let client = match Client::connect() {
        Ok(client) => client,
        Err(e) => return empty("unavailable", Some(e.to_string())),
    };
    let floor = match commands::floor(project, slug, &client) {
        Ok(Some(floor)) => floor,
        Ok(None) => return empty("not handed off", None),
        Err(e) => return empty("unavailable", Some(e.to_string())),
    };
    let off_plan = resolved.map_or_else(Vec::new, |resolved| {
        floor
            .off_plan(resolved)
            .into_iter()
            .map(|s| s.id.clone())
            .collect()
    });
    FloorView {
        status: "live".into(),
        detail: None,
        ops: Some(session_view(&floor.ops, &floor)),
        workers: floor
            .workers
            .iter()
            .map(|s| session_view(s, &floor))
            .collect(),
        off_plan,
        cost: floor.cost(),
    }
}

fn session_view(session: &SessionInfo, floor: &Floor) -> SessionView {
    SessionView {
        id: session.id.clone(),
        title: session.title.clone().unwrap_or_default(),
        agent: session.agent.clone().unwrap_or_default(),
        model: session.model.as_ref().map(ToString::to_string),
        state: if floor.active.contains(&session.id) {
            "busy"
        } else {
            "idle"
        }
        .into(),
        cost: session.cost,
        outcome: session.outcome.clone(),
    }
}

fn heading(path: &Path) -> String {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix("# ").map(str::trim))
                .map(str::to_string)
        })
        .unwrap_or_default()
}

/// Polls the tracker and the ops session's durable log, merging both into one
/// event stream. Replayed log events advance an exclusive sequence cursor.
pub fn subscribe(project: &Project, slug: &str, pressure: Option<Pressure>) -> Subscription {
    let (sender, receiver) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    let project = project.clone();
    let slug = slug.to_string();
    thread::spawn(move || {
        let mut last_snapshot: Option<Dashboard> = None;
        let mut last_problem: Option<String> = None;
        let mut log_session: Option<String> = None;
        let mut after: Option<u64> = None;
        while !stopped.load(Ordering::Relaxed) {
            match dashboard(&project, &slug, pressure) {
                Ok(dashboard) => {
                    last_problem = None;
                    if last_snapshot.as_ref() != Some(&dashboard) {
                        last_snapshot = Some(dashboard.clone());
                        if sender
                            .send(EventView {
                                kind: "snapshot".into(),
                                dashboard: Some(dashboard.clone()),
                                log: None,
                                message: None,
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                    if let Some(ops) = dashboard.floor.ops.as_ref()
                        && let Ok(client) = Client::connect()
                    {
                        if log_session.as_deref() != Some(ops.id.as_str()) {
                            log_session = Some(ops.id.clone());
                            after = None;
                        }
                        if let Ok(events) = client.session_log(&ops.id, after) {
                            for event in events {
                                let seq = event.get("seq").and_then(serde_json::Value::as_u64);
                                after = after.max(seq);
                                let kind = event
                                    .get("type")
                                    .and_then(serde_json::Value::as_str)
                                    .unwrap_or("event");
                                // The watermark repeats on every poll; it moves
                                // the cursor but is not a user-visible event.
                                if kind == "log.synced" {
                                    continue;
                                }
                                if sender
                                    .send(EventView {
                                        kind: "log".into(),
                                        dashboard: None,
                                        log: Some(LogView {
                                            session: ops.id.clone(),
                                            seq,
                                            kind: kind.into(),
                                            data: event.to_string(),
                                        }),
                                        message: None,
                                    })
                                    .is_err()
                                {
                                    return;
                                }
                            }
                        }
                    }
                }
                Err(e) => {
                    let message = e.to_string();
                    if last_problem.as_deref() != Some(&message) {
                        last_problem = Some(message.clone());
                        if sender
                            .send(EventView {
                                kind: "problem".into(),
                                dashboard: None,
                                log: None,
                                message: Some(message),
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                }
            }
            thread::sleep(Duration::from_secs(1));
        }
    });
    Subscription { receiver, stop }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ts_rs::Config;

    fn bindings() -> String {
        let config = Config::default().with_large_int("number");
        let declarations = [
            Dashboard::decl(&config),
            UsageView::decl(&config),
            ProviderUsage::decl(&config),
            UsageWindowView::decl(&config),
            TicketView::decl(&config),
            InboxView::decl(&config),
            FloorView::decl(&config),
            SessionView::decl(&config),
            LogView::decl(&config),
            EventView::decl(&config),
            ApproveRequest::decl(&config),
            TicketRequest::decl(&config),
            AnswerRequest::decl(&config),
            InboxRequest::decl(&config),
            ActionReply::decl(&config),
        ]
        .map(|declaration| declaration.replacen("type ", "export type ", 1));
        format!(
            "// Generated by ts-rs from crates/pneumo-core/src/view.rs. Do not edit.\n\n{}\n",
            declarations.join("\n\n")
        )
    }

    #[test]
    fn generated_types_are_current() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/src/api/types.ts");
        let expected = bindings();
        if std::env::var_os("UPDATE_TYPES").is_some() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &expected).unwrap();
            return;
        }
        let committed = fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(
            committed, expected,
            "web/src/api/types.ts is stale; run `UPDATE_TYPES=1 cargo test -p pneumo-core generated_types_are_current`"
        );
    }

    #[test]
    fn phases_follow_the_tickets() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(
            phase(&Feature::load(root.path(), "nothing").unwrap()),
            "planning"
        );
        let dir = Feature::dir(root.path(), "auth");
        fs::create_dir_all(dir.join("issues")).unwrap();
        fs::write(
            dir.join("spec.md"),
            "---\nprotocol: 1\nfeature: auth\nverification: \"true\"\n---\n",
        )
        .unwrap();
        let ticket = dir.join("issues/01-login.md");
        fs::write(
            &ticket,
            "---\nprotocol: 1\nroute: floor\nverify: \"true\"\ntouches: [\"src/*\"]\n---\n\n# 01: Login\n\n**Status:** claimed\n",
        )
        .unwrap();
        assert_eq!(
            phase(&Feature::load(root.path(), "auth").unwrap()),
            "implementing"
        );
        crate::tracker::set_ticket_status(&ticket, crate::model::Status::Resolved).unwrap();
        assert_eq!(
            phase(&Feature::load(root.path(), "auth").unwrap()),
            "review"
        );
    }
}
