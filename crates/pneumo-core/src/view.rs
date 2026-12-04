//! The view's read model and event stream. Front ends render these values and
//! never read tracker files themselves.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvError};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::commands::{self, Error, Floor, Project};
use crate::feature::{self, Feature};
use crate::model::Pressure;
use crate::opencode::{Client, SessionInfo};
use crate::planner::{self, PlannerView};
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
    /// The floor's latest tool calls and messages, newest first.
    pub activity: Vec<ActivityView>,
    /// The planner's conversation, mirrored from its terminal.
    pub planner: PlannerView,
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
    /// Blockers not yet resolved or wontfix.
    pub waiting_on: Vec<u32>,
    pub touches: Vec<String>,
    pub verify: String,
    /// The implementation commit its report names, once landed.
    pub commit: Option<String>,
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
    /// The ticket a worker session works, read from its title.
    pub ticket: Option<u32>,
    /// What the session did last, and when (ms since the epoch).
    pub doing: Option<String>,
    pub doing_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct ActivityView {
    /// Milliseconds since the epoch.
    pub at: i64,
    pub session: String,
    /// `ops`, or the worker's ticket number such as `02`.
    pub who: String,
    pub text: String,
    pub failed: bool,
}

/// One ticket's documents, for the view's detail pane.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct TicketDetail {
    pub number: u32,
    pub ticket: String,
    pub report: Option<String>,
    pub commit: Option<String>,
    /// `git show --stat --patch` of the commit, capped.
    pub diff: Option<String>,
}

/// The project with no feature in flight: where a new one starts.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct HomeView {
    /// The main checkout's path.
    pub project: String,
    /// Whether `pneumo init`'s files are committed, so a feature can start.
    pub ready: bool,
}

/// `snapshot` carries `dashboard`, `home` carries `home`, `problem` carries
/// `message`.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct EventView {
    pub kind: String,
    pub dashboard: Option<Dashboard>,
    pub home: Option<HomeView>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct FeatureRequest {
    pub name: String,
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
    let closed = |n: &u32| feature.ticket(*n).is_none_or(|b| b.status.is_closed());
    let tickets = feature
        .tickets
        .iter()
        .map(|t| TicketView {
            number: t.number,
            slug: t.slug.clone(),
            title: feature::heading(&t.path).unwrap_or_default(),
            status: t.status.as_str().into(),
            route: t.meta.route.as_str().into(),
            tier: t.meta.tier.as_str().into(),
            blocked_by: t.blocked_by.clone(),
            waiting_on: t
                .blocked_by
                .iter()
                .copied()
                .filter(|n| !closed(n))
                .collect(),
            touches: t.meta.touches.clone(),
            verify: t.meta.verify.clone(),
            commit: report_of(&feature, t).and_then(|r| r.meta.commit.clone()),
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
            question: feature::heading(&item.path).unwrap_or_default(),
        })
        .collect();
    let (floor, activity) = floor_view(project, slug, resolved.as_ref());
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
        activity,
        planner: planner::view(&project.root),
    })
}

fn report_of<'a>(feature: &'a Feature, t: &feature::Ticket) -> Option<&'a feature::Report> {
    let name = t.path.file_name()?;
    feature
        .reports
        .iter()
        .find(|r| r.path.file_name() == Some(name))
        .filter(|r| {
            r.meta
                .commit
                .as_deref()
                .is_some_and(|c| !c.starts_with('<'))
        })
}

/// A ticket's own file, its report, and the diff of the commit that landed it.
pub fn ticket_detail(project: &Project, slug: &str, number: u32) -> Result<TicketDetail, Error> {
    let feature = project.feature(slug)?;
    let Some(t) = feature.ticket(number) else {
        return Err(Error::Refused(format!("{slug} has no ticket {number:02}")));
    };
    let read = |path: &std::path::Path| std::fs::read_to_string(path).ok();
    let report = t
        .path
        .file_name()
        .map(|name| feature.dir.join("reports").join(name));
    let commit = report_of(&feature, t).and_then(|r| r.meta.commit.clone());
    let diff = commit
        .as_deref()
        .and_then(|sha| crate::git::show(&project.root, sha, 200_000).ok());
    Ok(TicketDetail {
        number,
        ticket: read(&t.path).unwrap_or_default(),
        report: report.as_deref().and_then(read),
        commit,
        diff,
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

/// Messages read per session on each poll: enough for the latest activity.
const RECENT_MESSAGES: usize = 6;
/// Activity entries the view keeps.
const ACTIVITY: usize = 60;

fn floor_view(
    project: &Project,
    slug: &str,
    resolved: Option<&Resolved>,
) -> (FloorView, Vec<ActivityView>) {
    let empty = |status: &str, detail: Option<String>| {
        let view = FloorView {
            status: status.into(),
            detail,
            ops: None,
            workers: Vec::new(),
            off_plan: Vec::new(),
            cost: 0.0,
        };
        (view, Vec::new())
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
    let mut activity = Vec::new();
    let root = format!("{}/", project.root.display());
    let mut session = |s: &SessionInfo, who: String| {
        let recent = client
            .messages(&s.id, RECENT_MESSAGES)
            .map(|messages| summarise(&messages, &s.id, &who, &root))
            .unwrap_or_default();
        let view = session_view(s, &floor, recent.first());
        activity.extend(recent);
        view
    };
    let ops = session(&floor.ops, "ops".into());
    let workers: Vec<SessionView> = floor
        .workers
        .iter()
        .map(|s| {
            let who = s.title.as_deref().and_then(ticket_of).map_or_else(
                || s.agent.clone().unwrap_or_default(),
                |n| format!("{n:02}"),
            );
            session(s, who)
        })
        .collect();
    activity.sort_by_key(|a| std::cmp::Reverse(a.at));
    activity.truncate(ACTIVITY);
    let off_plan = resolved.map_or_else(Vec::new, |resolved| {
        floor
            .off_plan(resolved)
            .into_iter()
            .map(|s| s.id.clone())
            .collect()
    });
    let view = FloorView {
        status: "live".into(),
        detail: None,
        ops: Some(ops),
        workers,
        off_plan,
        cost: floor.cost(),
    };
    (view, activity)
}

/// The ticket number in a worker session's title: `Implement ticket 03 …`
/// or `03: Title`.
fn ticket_of(title: &str) -> Option<u32> {
    let lower = title.to_lowercase();
    let digits = match lower.find("ticket ") {
        Some(i) => &lower[i + "ticket ".len()..],
        None => &lower[..],
    };
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    digits[..end].parse().ok()
}

/// One line per tool call or reply in `messages` (newest first, as opencode
/// returns them), newest first.
/// Paths come back relative to `root`, which ends in `/`.
fn summarise(
    messages: &[serde_json::Value],
    session: &str,
    who: &str,
    root: &str,
) -> Vec<ActivityView> {
    let mut out = Vec::new();
    for message in messages {
        let message_at = message
            .pointer("/time/created")
            .and_then(serde_json::Value::as_i64)
            .unwrap_or_default();
        let parts = message
            .get("content")
            .and_then(serde_json::Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        for part in parts.iter().rev() {
            let at = part
                .pointer("/time/created")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(message_at);
            let Some((text, failed)) = describe(part) else {
                continue;
            };
            let cd = format!("cd {} && ", root.trim_end_matches('/'));
            let text = text.replace(&cd, "").replace(root, "");
            out.push(ActivityView {
                at,
                session: session.into(),
                who: who.into(),
                text,
                failed,
            });
        }
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.at));
    out
}

fn describe(part: &serde_json::Value) -> Option<(String, bool)> {
    let str_at = |pointer: &str| part.pointer(pointer).and_then(serde_json::Value::as_str);
    let clip = |text: &str, max: usize| {
        let line = text
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("")
            .trim();
        if line.chars().count() > max {
            format!("{}…", line.chars().take(max).collect::<String>())
        } else {
            line.to_string()
        }
    };
    match str_at("/type")? {
        "text" => {
            let text = clip(&str_at("/text")?.replace(['*', '`'], ""), 140);
            (!text.is_empty()).then_some((text, false))
        }
        "tool" => {
            let name = str_at("/name").unwrap_or("tool");
            let input = |key: &str| str_at(&format!("/state/input/{key}"));
            let text = match name {
                "shell" => format!("$ {}", clip(input("command").unwrap_or(""), 100)),
                "read" => format!("read {}", input("path").unwrap_or("")),
                "write" | "edit" | "patch" => format!("edit {}", input("path").unwrap_or("")),
                "glob" | "grep" => format!("search {}", input("pattern").unwrap_or("")),
                "subagent" => format!(
                    "dispatch {} · {}",
                    input("agent").unwrap_or("worker"),
                    clip(input("description").unwrap_or(""), 60)
                ),
                other => other.to_string(),
            };
            let status = str_at("/state/status");
            let failed = status == Some("error");
            Some((text, failed))
        }
        _ => None,
    }
}

fn session_view(
    session: &SessionInfo,
    floor: &Floor,
    latest: Option<&ActivityView>,
) -> SessionView {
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
        ticket: session.title.as_deref().and_then(ticket_of),
        doing: latest.map(|a| a.text.clone()),
        doing_at: latest.map(|a| a.at),
    }
}

/// What the view shows now: the feature in flight (or `feature`, when named),
/// or the project's home when there is none.
pub fn state(
    home: &Project,
    feature: Option<&str>,
    pressure: Option<Pressure>,
) -> Result<EventView, Error> {
    Ok(match crate::setup::target(home, feature)? {
        Some((project, slug)) => EventView {
            kind: "snapshot".into(),
            dashboard: Some(dashboard(&project, &slug, pressure)?),
            home: None,
            message: None,
        },
        None => EventView {
            kind: "home".into(),
            dashboard: None,
            home: Some(HomeView {
                project: home.root.display().to_string(),
                ready: crate::git::in_head(&home.root, ".pneumo/config.toml"),
            }),
            message: None,
        },
    })
}

/// Polls the tracker and the floor, sending the view's state whenever it
/// changes: a feature's snapshot, or the home once no feature is in flight.
pub fn subscribe(
    home: &Project,
    feature: Option<String>,
    pressure: Option<Pressure>,
) -> Subscription {
    let (sender, receiver) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    let home = home.clone();
    thread::spawn(move || {
        let mut last: Option<EventView> = None;
        while !stopped.load(Ordering::Relaxed) {
            let event = state(&home, feature.as_deref(), pressure).unwrap_or_else(|e| EventView {
                kind: "problem".into(),
                dashboard: None,
                home: None,
                message: Some(e.to_string()),
            });
            if last.as_ref() != Some(&event) {
                last = Some(event.clone());
                if sender.send(event).is_err() {
                    break;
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
    use std::fs;
    use std::path::Path;
    use crate::planner::PlannerEntry;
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
            ActivityView::decl(&config),
            PlannerEntry::decl(&config),
            PlannerView::decl(&config),
            TicketDetail::decl(&config),
            HomeView::decl(&config),
            EventView::decl(&config),
            FeatureRequest::decl(&config),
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
    fn worker_titles_name_their_ticket() {
        assert_eq!(ticket_of("Implement ticket 03 category codes"), Some(3));
        assert_eq!(ticket_of("07: Validate creation input"), Some(7));
        assert_eq!(ticket_of("Extend 01 seam"), None);
    }

    #[test]
    fn activity_summarises_tool_calls_and_replies_newest_first() {
        let messages: Vec<serde_json::Value> = serde_json::from_str(
            r#"[
              {"time": {"created": 20}, "content": [
                {"type": "reasoning", "text": "thinking"},
                {"type": "tool", "name": "shell", "time": {"created": 21},
                 "state": {"status": "error", "input": {"command": "pneumo --help"}}},
                {"type": "text", "time": {"created": 22}, "text": "\n**Landed** `02`.\nMore"}
              ]},
              {"time": {"created": 10}, "content": [
                {"type": "tool", "name": "edit", "state": {"status": "completed", "input": {"path": "/repo/src/a.ts"}}},
                {"type": "tool", "name": "shell", "time": {"created": 10},
                 "state": {"status": "completed", "input": {"command": "cd /repo && bun test src/a.test.ts"}}},
                {"type": "tool", "name": "subagent", "time": {"created": 11},
                 "state": {"status": "completed", "input": {"agent": "worker", "description": "02: Fixed codes"}}}
              ]}
            ]"#,
        )
        .unwrap();
        let lines: Vec<(i64, String, bool)> = summarise(&messages, "s", "ops", "/repo/")
            .into_iter()
            .map(|a| (a.at, a.text, a.failed))
            .collect();
        assert_eq!(
            lines,
            [
                (22, "Landed 02.".to_string(), false),
                (21, "$ pneumo --help".to_string(), true),
                (11, "dispatch worker · 02: Fixed codes".to_string(), false),
                (10, "$ bun test src/a.test.ts".to_string(), false),
                (10, "edit src/a.ts".to_string(), false),
            ]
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
