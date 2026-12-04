//! Every user action, as one function each. Front ends (the CLI, the web
//! server, a future TUI) parse their input, call one of these, and render
//! the result; they hold no logic of their own.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use crate::config::ProjectConfig;
use crate::feature::{self, Feature, InboxItem};
use crate::model::{InboxStatus, Mode, Pressure, Route, Status};
use crate::opencode::{self, Client, NewSession, PermissionRule, SessionInfo};
use crate::plans::{self, Plans, Resolved};
use crate::policy::{self, Action, Effect, Role};
use crate::{git, glob, shell, tracker};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Feature(#[from] feature::Error),
    #[error(transparent)]
    Tracker(#[from] tracker::Error),
    #[error(transparent)]
    Git(#[from] git::Error),
    #[error(transparent)]
    Opencode(#[from] opencode::Error),
    #[error(transparent)]
    Plans(#[from] plans::Error),
    #[error("{0}")]
    Io(String),
    /// The command was understood and refused; the message says why and what to do.
    #[error("{0}")]
    Refused(String),
}

fn refused<T>(message: impl Into<String>) -> Result<T, Error> {
    Err(Error::Refused(message.into()))
}

/// A project checkout: the repository root, usually a feature worktree.
#[derive(Debug, Clone)]
pub struct Project {
    pub root: PathBuf,
}

impl Project {
    pub fn discover(cwd: &Path) -> Project {
        Project {
            root: git::project_root(cwd),
        }
    }

    /// The feature to act on: `explicit`, or the one named by the checked-out
    /// `pneumo/<feature>` branch.
    pub fn feature_slug(&self, explicit: Option<&str>) -> Result<String, Error> {
        if let Some(slug) = explicit {
            return Ok(slug.to_string());
        }
        match git::current_branch(&self.root)? {
            Some(branch) if branch.starts_with("pneumo/") => {
                Ok(branch["pneumo/".len()..].to_string())
            }
            _ => refused("not on a pneumo/<feature> branch; pass --feature <feature>"),
        }
    }

    pub fn feature(&self, slug: &str) -> Result<Feature, Error> {
        Ok(Feature::load(&self.root, slug)?)
    }

    /// The ops session working this feature, recorded machine-locally.
    pub fn ops_session(&self, slug: &str) -> Option<String> {
        self.ops_sessions(slug).pop()
    }

    /// Every ops session started on this feature, oldest first.
    pub fn ops_sessions(&self, slug: &str) -> Vec<String> {
        fs::read_to_string(self.ops_record(slug))
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(String::from)
            .collect()
    }

    fn set_ops_session(&self, slug: &str, id: &str) -> Result<(), Error> {
        let path = self.ops_record(slug);
        let io = |e: std::io::Error| Error::Io(format!("{}: {e}", path.display()));
        fs::create_dir_all(path.parent().unwrap_or(&self.root)).map_err(io)?;
        let mut all = self.ops_sessions(slug);
        all.push(id.to_string());
        fs::write(&path, all.join("\n") + "\n").map_err(io)
    }

    fn ops_record(&self, slug: &str) -> PathBuf {
        self.root
            .join(".pneumo")
            .join("local")
            .join("ops")
            .join(slug)
    }

    /// The workers' conventions file, when the project has one.
    pub fn conventions(&self) -> Option<PathBuf> {
        let path = PathBuf::from(".pneumo").join("conventions.md");
        self.root.join(&path).exists().then_some(path)
    }

    fn forward_markers(&self, slug: &str) -> PathBuf {
        self.root
            .join(".pneumo")
            .join("local")
            .join("forwarded")
            .join(slug)
    }
}

fn check_verification(
    role: Role,
    subject: &str,
    command: &str,
    verify_commands: &[String],
) -> Result<(), Error> {
    shell::check(role, command, verify_commands).map_err(|reason| {
        Error::Refused(format!(
            "{subject} can't run under this project's verify commands: {reason}. \
             Amend it or add the command to .pneumo/config.toml and run `pneumo init`"
        ))
    })
}

/// Moves `needs-triage` tickets to `ready-for-agent`: all of them, or the
/// numbers given. Returns the tickets approved. Approval refuses verification
/// commands that the planner or ops cannot run before changing any status.
pub fn approve(project: &Project, slug: &str, numbers: &[u32]) -> Result<Vec<u32>, Error> {
    let _lock = tracker::Lock::acquire(&project.root)?;
    let feature = project.feature(slug)?;
    let Some(spec) = &feature.spec else {
        return refused(format!(
            "{slug} has no spec.md yet; tickets come after the spec"
        ));
    };
    let verify = ProjectConfig::load(&project.root)
        .map_err(|e| Error::Io(e.to_string()))?
        .verify_commands;
    check_verification(
        Role::Planner,
        "spec verification",
        &spec.meta.verification,
        &verify,
    )?;
    let chosen: Vec<&feature::Ticket> = if numbers.is_empty() {
        feature
            .tickets
            .iter()
            .filter(|t| t.status == Status::NeedsTriage)
            .collect()
    } else {
        numbers
            .iter()
            .map(|&n| ticket(&feature, n))
            .collect::<Result<_, _>>()?
    };
    if let Some(t) = chosen.iter().find(|t| t.status != Status::NeedsTriage) {
        return refused(format!(
            "ticket {:02} is {}, not needs-triage",
            t.number, t.status
        ));
    }
    for t in chosen.iter().filter(|t| t.meta.route == Route::Floor) {
        check_verification(
            Role::Ops,
            &format!("ticket {:02} verify", t.number),
            &t.meta.verify,
            &verify,
        )?;
    }
    for t in &chosen {
        tracker::set_ticket_status(&t.path, Status::ReadyForAgent)?;
    }
    commit_plan(project, slug)?;
    Ok(chosen.iter().map(|t| t.number).collect())
}

/// Commits the approved plan: the feature's tracker and the domain docs.
/// Approval is the moment the plan becomes the floor's contract, so the floor
/// never has to commit anything but tickets.
fn commit_plan(project: &Project, slug: &str) -> Result<(), Error> {
    let tracker = format!(".scratch/{slug}/");
    let plan: Vec<String> = git::dirty_files(&project.root)?
        .into_iter()
        .filter(|f| {
            f.starts_with(&tracker)
                || f == "GLOSSARY.md"
                || f.ends_with("/GLOSSARY.md")
                || f.starts_with("docs/adr/")
                || f.contains("/docs/adr/")
        })
        .collect();
    if !plan.is_empty() {
        git::commit_paths(&project.root, &plan, &format!("{slug}: plan"))?;
    }
    Ok(())
}

/// Rules that govern floor agents, ignoring consecutive duplicates. A feature
/// worktree sits below its main checkout, so opencode merges both copies of
/// the project's generated verify allow. Repeating a rule is a no-op when the
/// last match wins.
fn governed_permissions(permissions: &[PermissionRule]) -> Vec<&PermissionRule> {
    let governed = [Action::Edit, Action::Shell, Action::Subagent].map(Action::as_str);
    let mut rules: Vec<&PermissionRule> = permissions
        .iter()
        .filter(|rule| governed.contains(&rule.action.as_str()))
        .collect();
    rules.dedup();
    rules
}

/// Checks that opencode runs each floor agent here under exactly Pneumo's
/// rules. A project's `.opencode/` can append permission rules to a global
/// agent, and the last matching rule wins, so the rules that count are the
/// ones opencode resolves for this directory, not the files Pneumo installed.
pub fn check_floor_agents(project: &Project, client: &Client) -> Result<(), Error> {
    let verify = ProjectConfig::load(&project.root)
        .map_err(|e| Error::Io(e.to_string()))?
        .verify_commands;
    for role in [Role::Ops, Role::Worker, Role::WorkerStrong] {
        let name = role
            .opencode_agent()
            .expect("floor roles are opencode agents");
        let Some(agent) = client.agent(name, &project.root)? else {
            return refused(format!(
                "opencode has no `{name}` agent for this project; run `pneumo install`"
            ));
        };
        if let Some(steps) = agent.steps {
            return refused(format!(
                "opencode's `{name}` agent here sets `steps: {steps}`; Go-backed agents run without it, \
                 so remove it from the agent's config"
            ));
        }
        let extras = if role == Role::Ops {
            verify.as_slice()
        } else {
            &[]
        };
        let expected: Vec<PermissionRule> = policy::rules(role)
            .into_iter()
            .map(|rule| (rule.action, rule.resource, rule.effect))
            .chain(
                extras
                    .iter()
                    .map(|cmd| (Action::Shell, cmd.clone(), Effect::Allow)),
            )
            .map(|(action, resource, effect)| PermissionRule {
                action: action.as_str().into(),
                resource,
                effect: effect.as_str().into(),
            })
            .collect();
        let actual = governed_permissions(&agent.permissions);
        let show = |rule: Option<&PermissionRule>| {
            rule.map_or("nothing".into(), |r| {
                format!("`{} {} {}`", r.action, r.resource, r.effect)
            })
        };
        if let Some(i) = (0..expected.len().max(actual.len()))
            .find(|&i| expected.get(i) != actual.get(i).copied())
        {
            return refused(format!(
                "opencode's `{name}` agent here doesn't run under Pneumo's rules: rule {} is {}, \
                 expected {}. Permissions for Pneumo's agents come only from `pneumo install` and \
                 the verify commands in .pneumo/config.toml.",
                i + 1,
                show(actual.get(i).copied()),
                show(expected.get(i)),
            ));
        }
    }
    Ok(())
}

/// The floor's models and budget for `slug`: the pressure from `flag`, else
/// the spec, else the project, else the plans' default.
pub fn plan(
    project: &Project,
    slug: Option<&str>,
    flag: Option<Pressure>,
) -> Result<Resolved, Error> {
    let plans = Plans::load(&Plans::path(&crate::setup::config_home()))?;
    let config = ProjectConfig::load(&project.root).map_err(|e| Error::Io(e.to_string()))?;
    let spec = match slug {
        Some(slug) => project.feature(slug)?.spec.and_then(|s| s.meta.pressure),
        None => None,
    };
    Ok(plans::resolve(&plans, &config, spec, flag)?)
}

/// Everything that must hold before the floor is sent work: the agents'
/// rules, a plan whose models opencode offers and doesn't train on, and no
/// yolo at low pressure.
fn floor_ready(
    project: &Project,
    slug: &str,
    flag: Option<Pressure>,
    client: &Client,
) -> Result<Resolved, Error> {
    check_floor_agents(project, client)?;
    let resolved = plan(project, Some(slug), flag)?;
    let problems = plans::check_catalog(&resolved, &client.models()?);
    if !problems.is_empty() {
        return refused(format!(
            "the {} plan can't run: {}",
            resolved.pressure,
            problems.join("; ")
        ));
    }
    let yolo = project
        .feature(slug)?
        .spec
        .is_some_and(|s| s.meta.mode == Mode::Yolo);
    if yolo && resolved.pressure == Pressure::Low {
        return refused("yolo mode needs pressure normal or above");
    }
    Ok(resolved)
}

/// The lines every message that starts floor work carries.
fn brief(resolved: &Resolved) -> String {
    format!(
        "Models: worker = {}, worker-strong = {}. Dispatch each worker with its tier's model as the \
         subagent tool's `model` parameter.\n\
         Budget: {} verify runs per ticket, unless its frontmatter sets `budget`.\n",
        resolved.worker.model, resolved.worker_strong.model, resolved.runs
    )
}

/// Tells the floor that `approved` tickets are ready: a HANDOFF to a new ops
/// session the first time, a follow-up to the same session after that.
/// Upstairs tickets stay with the planner. Returns the ops session id, or
/// `None` when no floor ticket was approved.
pub fn handoff(
    project: &Project,
    slug: &str,
    approved: &[u32],
    flag: Option<Pressure>,
    client: &Client,
) -> Result<Option<String>, Error> {
    let feature = project.feature(slug)?;
    let floor: Vec<String> = approved
        .iter()
        .filter_map(|&n| feature.ticket(n))
        .filter(|t| t.meta.route == Route::Floor)
        .map(|t| format!("{:02} ({})", t.number, t.meta.tier))
        .collect();
    if floor.is_empty() {
        return Ok(None);
    }
    let resolved = floor_ready(project, slug, flag, client)?;
    let floor = floor.join(", ");
    match project.ops_session(slug) {
        Some(session) => {
            let text = format!(
                "MORE TICKETS READY for feature `{slug}`: {floor}. Add them to the frontier you're working.\n{}",
                brief(&resolved)
            );
            client.prompt(&session, &text)?;
            Ok(Some(session))
        }
        None => {
            let mut text = format!(
                "HANDOFF: feature `{slug}`.\nSpec: .scratch/{slug}/spec.md\nReady floor tickets: {floor}\n"
            );
            if let Some(conventions) = project.conventions() {
                text.push_str(&format!("Conventions: {}\n", conventions.display()));
            }
            text.push_str(&brief(&resolved));
            text.push_str("Work the frontier as your steps describe.");
            start_ops(project, slug, &resolved, client, &text).map(Some)
        }
    }
}

/// Starts a fresh ops session on the feature, replacing any previous one.
/// The tracker on disk is the whole hand-over: claimed tickets show what the
/// last session was doing.
pub fn resume(
    project: &Project,
    slug: &str,
    flag: Option<Pressure>,
    client: &Client,
) -> Result<String, Error> {
    let resolved = floor_ready(project, slug, flag, client)?;
    if let Some(previous) = project.ops_session(slug)
        && client.active()?.contains(&previous)
    {
        client.interrupt(&previous)?;
    }
    let text = format!(
        "RESUME: feature `{slug}`. A previous ops session stopped part-way. Read .scratch/{slug}/: \
         claimed tickets are yours to finish. A worker may have left finished work uncommitted \
         inside a ticket's touches: write that ticket's report and `pneumo land` it, and \
         redispatch the ticket if land is red. Then work the frontier as your steps describe.\n{}",
        brief(&resolved)
    );
    start_ops(project, slug, &resolved, client, &text)
}

fn start_ops(
    project: &Project,
    slug: &str,
    resolved: &Resolved,
    client: &Client,
    text: &str,
) -> Result<String, Error> {
    let session = client.create_session(&NewSession {
        agent: "ops",
        model: Some(resolved.ops.model.clone()),
        directory: &project.root,
        title: format!("pneumo: {slug}"),
    })?;
    project.set_ops_session(slug, &session.id)?;
    client.prompt(&session.id, text)?;
    Ok(session.id)
}

/// Answers an open inbox item: the answer goes to ops, which logs it in the
/// ticket's report and resumes the ticket.
pub fn answer(
    project: &Project,
    slug: &str,
    inbox: &str,
    text: &str,
    client: &Client,
) -> Result<(), Error> {
    let Some(session) = project.ops_session(slug) else {
        return refused(format!(
            "{slug} has no ops session; run `pneumo resume` to start one"
        ));
    };
    check_floor_agents(project, client)?;
    let _lock = tracker::Lock::acquire(&project.root)?;
    let feature = project.feature(slug)?;
    let item = inbox_item(&feature, inbox)?;
    if item.meta.status != InboxStatus::Open {
        return refused(format!("inbox {inbox} is {}, not open", item.meta.status));
    }
    let number = ticket_number(&item.meta.ticket)
        .ok_or_else(|| Error::Refused(format!("inbox {inbox} names no ticket")))?;
    let message = format!(
        "INBOX {inbox} ANSWERED (ticket {number:02}): {text}\n\
         Log this answer verbatim under Clarifications in ticket {number:02}'s report, then resume ticket {number:02}."
    );
    client.prompt(&session, &message)?;
    tracker::set_inbox_status(&item.path, InboxStatus::Answered)?;
    let still_open = feature.inbox.iter().any(|other| {
        other.path != item.path
            && other.meta.status == InboxStatus::Open
            && ticket_number(&other.meta.ticket) == Some(number)
    });
    let t = ticket(&feature, number)?;
    if t.status == Status::NeedsInfo && !still_open {
        tracker::set_ticket_status(&t.path, Status::Claimed)?;
    }
    Ok(())
}

/// The floor as opencode sees it: the ops session and the workers it started.
#[derive(Debug, Clone)]
pub struct Floor {
    pub ops: SessionInfo,
    pub workers: Vec<SessionInfo>,
    /// What the ops sessions this one replaced spent, with their workers.
    pub earlier: f64,
    /// Ids of the sessions running right now.
    pub active: Vec<String>,
}

impl Floor {
    pub fn cost(&self) -> f64 {
        self.earlier + self.ops.cost + self.workers.iter().map(|w| w.cost).sum::<f64>()
    }

    /// Sessions that ran on a model the plan doesn't name for their role.
    pub fn off_plan<'a>(&'a self, resolved: &Resolved) -> Vec<&'a SessionInfo> {
        let workers = [&resolved.worker.model, &resolved.worker_strong.model];
        let ops = std::iter::once(&self.ops).filter(|s| {
            s.model
                .as_ref()
                .is_some_and(|m| !m.equivalent_to(&resolved.ops.model))
        });
        let workers = self.workers.iter().filter(move |s| {
            s.model
                .as_ref()
                .is_some_and(|m| !workers.iter().any(|planned| m.equivalent_to(planned)))
        });
        ops.chain(workers).collect()
    }
}

/// The floor for `slug`, or `None` before its first handoff.
pub fn floor(project: &Project, slug: &str, client: &Client) -> Result<Option<Floor>, Error> {
    let sessions = project.ops_sessions(slug);
    let Some((session, earlier)) = sessions.split_last() else {
        return Ok(None);
    };
    // opencode 2.4.2 reports zero cost for Go sessions; price their tokens
    // from the catalog so the measured usage still has a dollar value.
    let catalog = client.models().unwrap_or_default();
    let priced = |mut session: SessionInfo| {
        if session.cost == 0.0
            && let Some(model) = &session.model
            && let Some(info) = catalog
                .iter()
                .find(|info| info.provider_id == model.provider_id && info.id == model.id)
        {
            session.cost = info.cost_of(&session.tokens);
        }
        session
    };
    // A session opencode no longer has counts as nothing spent.
    let spent = |id: &String| {
        client.session(id).map_or(0.0, |s| priced(s).cost)
            + client
                .children(id)
                .map_or(0.0, |c| c.into_iter().map(|s| priced(s).cost).sum())
    };
    Ok(Some(Floor {
        ops: priced(client.session(session)?),
        workers: client.children(session)?.into_iter().map(priced).collect(),
        earlier: earlier.iter().map(spent).sum(),
        active: client.active()?,
    }))
}

/// Claims a ticket on the frontier.
pub fn claim(project: &Project, slug: &str, number: u32) -> Result<(), Error> {
    let _lock = tracker::Lock::acquire(&project.root)?;
    let feature = project.feature(slug)?;
    if let Err(refusal) = feature.check_claim(number) {
        return refused(format!(
            "ticket {number:02} isn't on the frontier: {refusal}"
        ));
    }
    tracker::set_ticket_status(&ticket(&feature, number)?.path, Status::Claimed)?;
    Ok(())
}

/// Resolves a claimed ticket, once its commit stays inside the ticket's
/// `touches`. The feature's own tracker may ride along: its status lines and
/// reports, which workers can't write anyway.
pub fn resolve(project: &Project, slug: &str, number: u32, commit: &str) -> Result<(), Error> {
    let _lock = tracker::Lock::acquire(&project.root)?;
    resolve_locked(project, slug, number, commit)
}

fn resolve_locked(project: &Project, slug: &str, number: u32, commit: &str) -> Result<(), Error> {
    let feature = project.feature(slug)?;
    let t = ticket(&feature, number)?;
    if t.status != Status::Claimed {
        return refused(format!(
            "ticket {number:02} is {}; only a claimed ticket resolves",
            t.status
        ));
    }
    let tracker_files = format!(".scratch/{slug}/*");
    let in_touches = |file: &String| t.meta.touches.iter().any(|p| glob::matches(p, file));
    let changed = git::changed_files(&project.root, commit)?;
    let outside: Vec<&String> = changed
        .iter()
        .filter(|file| !in_touches(file) && !glob::matches(&tracker_files, file))
        .collect();
    if !outside.is_empty() {
        let outside: Vec<&str> = outside.iter().map(|f| f.as_str()).collect();
        return refused(format!(
            "commit {commit} changes files outside ticket {number:02}'s touches: {}. \
             That's a Tier 1 question for the inbox.",
            outside.join(", ")
        ));
    }
    if !changed.iter().any(in_touches) {
        return refused(format!(
            "commit {commit} changes nothing in ticket {number:02}'s touches; \
             resolve with the commit that implements it"
        ));
    }
    tracker::set_ticket_status(&t.path, Status::Resolved)?;
    Ok(())
}

/// What `land` committed.
#[derive(Debug)]
pub struct Landed {
    /// The implementation commit.
    pub commit: String,
    /// Changed files outside this ticket's touches, left uncommitted: other
    /// tickets' work in progress, or strays.
    pub left: Vec<String>,
}

/// Lands a claimed ticket in one step: runs its `verify`, commits only the
/// changes inside its `touches` as `<NN>: <title>`, resolves it, writes that
/// SHA into its report, and commits the feature's tracker as `<NN>: report`.
/// A red `verify` changes nothing. The report must already be written.
pub fn land(project: &Project, slug: &str, number: u32) -> Result<Landed, Error> {
    let feature = project.feature(slug)?;
    let t = ticket(&feature, number)?;
    if t.status != Status::Claimed {
        return refused(format!(
            "ticket {number:02} is {}; only a claimed ticket lands",
            t.status
        ));
    }
    let name = t.path.file_name().expect("ticket files have names");
    let report = feature.dir.join("reports").join(name);
    if !report.exists() {
        return refused(format!(
            "write .scratch/{slug}/reports/{} from the template first; land fills in its commit",
            name.to_string_lossy()
        ));
    }
    if t.meta.route == Route::Floor {
        let verify = ProjectConfig::load(&project.root)
            .map_err(|e| Error::Io(e.to_string()))?
            .verify_commands;
        check_verification(
            Role::Ops,
            &format!("ticket {number:02} verify"),
            &t.meta.verify,
            &verify,
        )?;
    }
    run_verify(project, number, &t.meta.verify)?;

    let _lock = tracker::Lock::acquire(&project.root)?;
    let tracker_dir = format!(".scratch/{slug}/");
    let (inside, outside): (Vec<String>, Vec<String>) = git::dirty_files(&project.root)?
        .into_iter()
        .filter(|f| !f.starts_with(&tracker_dir))
        .partition(|f| t.meta.touches.iter().any(|p| glob::matches(p, f)));
    if inside.is_empty() {
        return refused(format!(
            "nothing inside ticket {number:02}'s touches has changed; there is nothing to land"
        ));
    }
    let title = feature::heading(&t.path).unwrap_or_else(|| format!("{number:02}: {}", t.slug));
    let commit = git::commit_paths(&project.root, &inside, &title)?;
    resolve_locked(project, slug, number, &commit)?;
    tracker::set_report_commit(&report, &commit)?;
    let tracker_changes: Vec<String> = git::dirty_files(&project.root)?
        .into_iter()
        .filter(|f| f.starts_with(&tracker_dir))
        .collect();
    git::commit_paths(
        &project.root,
        &tracker_changes,
        &format!("{number:02}: report"),
    )?;
    Ok(Landed {
        commit,
        left: outside,
    })
}

/// Runs a ticket's `verify` in the project root; a red run is refused with
/// the tail of its output.
fn run_verify(project: &Project, number: u32, verify: &str) -> Result<(), Error> {
    let output = std::process::Command::new("sh")
        .arg("-c")
        .arg(verify)
        .current_dir(&project.root)
        .output()
        .map_err(|e| Error::Io(format!("ticket {number:02} verify `{verify}`: {e}")))?;
    if output.status.success() {
        return Ok(());
    }
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let lines: Vec<&str> = text.lines().collect();
    let tail = lines[lines.len().saturating_sub(30)..].join("\n");
    refused(format!(
        "ticket {number:02} verify `{verify}` is red ({}); nothing was committed.\n{tail}",
        output.status
    ))
}

/// Marks a claimed ticket `needs-info` once ops has written its inbox item.
pub fn ask(project: &Project, slug: &str, number: u32, inbox: &str) -> Result<(), Error> {
    let _lock = tracker::Lock::acquire(&project.root)?;
    let feature = project.feature(slug)?;
    let t = ticket(&feature, number)?;
    let item = inbox_item(&feature, inbox)?;
    if ticket_number(&item.meta.ticket) != Some(number) {
        return refused(format!(
            "inbox {inbox} is about ticket {}, not {number:02}",
            item.meta.ticket
        ));
    }
    match t.status {
        Status::Claimed => tracker::set_ticket_status(&t.path, Status::NeedsInfo)?,
        Status::NeedsInfo => {}
        other => {
            return refused(format!(
                "ticket {number:02} is {other}; only claimed work asks"
            ));
        }
    }
    Ok(())
}

/// Sends an inbox item to the planner: marks it forwarded and wakes
/// `pneumo wait`.
pub fn forward(project: &Project, slug: &str, inbox: &str) -> Result<(), Error> {
    let _lock = tracker::Lock::acquire(&project.root)?;
    let feature = project.feature(slug)?;
    let item = inbox_item(&feature, inbox)?;
    if item.meta.status != InboxStatus::Open {
        return refused(format!("inbox {inbox} is already {}", item.meta.status));
    }
    tracker::set_inbox_status(&item.path, InboxStatus::Forwarded)?;
    let markers = project.forward_markers(slug);
    let io = |e: std::io::Error| Error::Io(format!("{}: {e}", markers.display()));
    fs::create_dir_all(&markers).map_err(io)?;
    fs::write(markers.join(inbox), "").map_err(io)?;
    Ok(())
}

/// Sends a ticket back to `needs-triage` after an amendment.
pub fn retriage(project: &Project, slug: &str, number: u32) -> Result<(), Error> {
    let _lock = tracker::Lock::acquire(&project.root)?;
    let feature = project.feature(slug)?;
    let t = ticket(&feature, number)?;
    if t.status == Status::Claimed && t.meta.route == Route::Floor {
        return refused(format!(
            "floor ticket {number:02} is being worked; retriage it once it resolves or asks"
        ));
    }
    tracker::set_ticket_status(&t.path, Status::NeedsTriage)?;
    Ok(())
}

/// Why `pneumo wait` woke up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wake {
    /// The human forwarded these inbox items.
    Forwarded(Vec<String>),
    /// Floor work has started and no floor ticket is ready or claimed:
    /// everything is resolved or waiting on the human.
    FloorIdle,
}

/// The floor is idle once work has started and no floor ticket is active.
/// Waiting for the first approval is not an idle floor: the planner starts its
/// waiter before asking the human to approve.
fn floor_idle(feature: &Feature) -> bool {
    if feature
        .tickets
        .iter()
        .any(|t| t.status == Status::NeedsTriage)
    {
        return false;
    }
    let floor: Vec<&feature::Ticket> = feature
        .tickets
        .iter()
        .filter(|t| t.meta.route == Route::Floor)
        .collect();
    floor.is_empty()
        || (floor.iter().any(|t| t.status != Status::NeedsTriage)
            && !floor
                .iter()
                .any(|t| matches!(t.status, Status::ReadyForAgent | Status::Claimed)))
}

/// Blocks until the human forwards an inbox item or the floor goes idle after
/// work starts.
pub fn wait(project: &Project, slug: &str, poll: Duration) -> Result<Wake, Error> {
    loop {
        let forwarded = take_markers(&project.forward_markers(slug))?;
        if !forwarded.is_empty() {
            return Ok(Wake::Forwarded(forwarded));
        }
        let feature = project.feature(slug)?;
        if floor_idle(&feature) {
            return Ok(Wake::FloorIdle);
        }
        thread::sleep(poll);
    }
}

fn take_markers(dir: &Path) -> Result<Vec<String>, Error> {
    let io = |e: std::io::Error| Error::Io(format!("{}: {e}", dir.display()));
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io(e)),
    };
    let mut names = Vec::new();
    for entry in entries {
        let path = entry.map_err(io)?.path();
        fs::remove_file(&path).map_err(io)?;
        names.extend(path.file_name().map(|n| n.to_string_lossy().into_owned()));
    }
    names.sort();
    Ok(names)
}

fn ticket(feature: &Feature, number: u32) -> Result<&feature::Ticket, Error> {
    feature
        .ticket(number)
        .ok_or_else(|| Error::Refused(format!("{} has no ticket {number:02}", feature.slug)))
}

fn inbox_item<'f>(feature: &'f Feature, id: &str) -> Result<&'f InboxItem, Error> {
    feature
        .inbox
        .iter()
        .find(|item| item.path.file_stem().is_some_and(|s| s == id))
        .ok_or_else(|| Error::Refused(format!("{} has no inbox item {id}", feature.slug)))
}

/// `"03-login"` or `"03"` → 3.
fn ticket_number(reference: &str) -> Option<u32> {
    reference.split('-').next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    struct Repo {
        dir: tempfile::TempDir,
        project: Project,
    }

    impl Repo {
        fn new() -> Repo {
            let dir = tempfile::tempdir().unwrap();
            let git = |args: &[&str]| {
                let ok = Command::new("git")
                    .arg("-C")
                    .arg(dir.path())
                    .args(args)
                    .output()
                    .unwrap()
                    .status
                    .success();
                assert!(ok, "git {args:?}");
            };
            git(&["init", "-q", "-b", "pneumo/auth"]);
            git(&["config", "user.email", "t@t"]);
            git(&["config", "user.name", "t"]);
            fs::write(dir.path().join(".gitignore"), ".pneumo/local/\n").unwrap();
            fs::create_dir_all(dir.path().join(".pneumo")).unwrap();
            fs::write(
                dir.path().join(".pneumo/config.toml"),
                "verify_commands = [\"true *\", \"false *\"]\n",
            )
            .unwrap();
            git(&["add", ".gitignore", ".pneumo/config.toml"]);
            git(&["commit", "-q", "-m", "ignore pneumo local state"]);
            let feature = dir.path().join(".scratch/auth");
            fs::create_dir_all(feature.join("issues")).unwrap();
            fs::create_dir_all(feature.join("inbox")).unwrap();
            fs::write(
                feature.join("spec.md"),
                "---\nprotocol: 1\nfeature: auth\nverification: \"true\"\n---\n",
            )
            .unwrap();
            let project = Project {
                root: dir.path().to_path_buf(),
            };
            Repo { dir, project }
        }

        fn ticket(&self, name: &str, status: &str, touches: &str) {
            let text = format!(
                "---\nprotocol: 1\nroute: floor\nverify: \"true\"\ntouches: [\"{touches}\"]\n---\n\n\
                 # {name}\n\n**Blocked by:** None\n\n**Status:** {status}\n"
            );
            fs::write(
                self.dir
                    .path()
                    .join(format!(".scratch/auth/issues/{name}.md")),
                text,
            )
            .unwrap();
        }

        fn status(&self, number: u32) -> Status {
            self.project
                .feature("auth")
                .unwrap()
                .ticket(number)
                .unwrap()
                .status
        }

        fn commit(&self, file: &str) -> String {
            self.commit_text(file, "x")
        }

        fn commit_text(&self, file: &str, text: &str) -> String {
            let path = self.dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            let run = |args: &[&str]| {
                let out = Command::new("git")
                    .arg("-C")
                    .arg(self.dir.path())
                    .args(args)
                    .output()
                    .unwrap();
                String::from_utf8(out.stdout).unwrap().trim().to_string()
            };
            run(&["add", "-A"]);
            run(&["commit", "-q", "-m", file]);
            run(&["rev-parse", "HEAD"])
        }

        fn git(&self, args: &[&str]) -> String {
            let out = Command::new("git")
                .arg("-C")
                .arg(self.dir.path())
                .args(args)
                .output()
                .unwrap();
            String::from_utf8(out.stdout).unwrap().trim().to_string()
        }

        fn write(&self, file: &str, text: &str) {
            let path = self.dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        fn report(&self, name: &str) {
            self.write(
                &format!(".scratch/auth/reports/{name}.md"),
                &format!("---\nprotocol: 1\nticket: {name}\nround: 1\nby: ops\ncommit: <sha>\n---\n\n# Report\n"),
            );
        }

        /// A claimed ticket 01 whose plan is committed.
        fn claimed(&self, verify: &str) {
            self.ticket("01-login", "needs-triage", "src/auth/*");
            let path = self.dir.path().join(".scratch/auth/issues/01-login.md");
            let text = fs::read_to_string(&path)
                .unwrap()
                .replace("verify: \"true\"", &format!("verify: \"{verify}\""));
            fs::write(path, text).unwrap();
            approve(&self.project, "auth", &[]).unwrap();
            claim(&self.project, "auth", 1).unwrap();
        }
    }

    #[test]
    fn approve_commits_the_plan() {
        let r = Repo::new();
        r.ticket("01-login", "needs-triage", "src/auth/*");
        r.write("GLOSSARY.md", "# Glossary\n");
        r.write("src/stray.rs", "x");
        approve(&r.project, "auth", &[]).unwrap();
        assert_eq!(r.git(&["log", "-1", "--format=%s"]), "auth: plan");
        assert_eq!(
            r.git(&["status", "--porcelain", "--", ".scratch", "GLOSSARY.md"]),
            ""
        );
        assert_eq!(
            r.git(&["status", "--porcelain", "-uall", "--", "src"]),
            "?? src/stray.rs"
        );
    }

    #[test]
    fn land_commits_the_ticket_resolves_it_and_commits_the_tracker() {
        let r = Repo::new();
        r.claimed("true");
        r.write("src/auth/login.rs", "login");
        r.write("src/other/wip.rs", "another worker's file");
        r.report("01-login");

        let landed = land(&r.project, "auth", 1).unwrap();

        assert_eq!(r.status(1), Status::Resolved);
        assert_eq!(r.git(&["log", "-1", "--format=%s", "HEAD~1"]), "01-login");
        assert_eq!(
            r.git(&["show", "--name-only", "--format=", "HEAD~1"]),
            "src/auth/login.rs"
        );
        assert_eq!(r.git(&["rev-parse", "HEAD~1"]), landed.commit);
        assert_eq!(r.git(&["log", "-1", "--format=%s"]), "01: report");
        assert_eq!(r.git(&["status", "--porcelain", "--", ".scratch"]), "");
        let report =
            fs::read_to_string(r.dir.path().join(".scratch/auth/reports/01-login.md")).unwrap();
        assert!(
            report.contains(&format!("commit: {}", landed.commit)),
            "{report}"
        );
        assert_eq!(landed.left, ["src/other/wip.rs"]);
    }

    #[test]
    fn land_refuses_a_red_verify_and_changes_nothing() {
        let r = Repo::new();
        r.claimed("false");
        r.write("src/auth/login.rs", "login");
        r.report("01-login");
        let head = r.git(&["rev-parse", "HEAD"]);

        let err = land(&r.project, "auth", 1).unwrap_err().to_string();

        assert!(err.contains("verify"), "{err}");
        assert_eq!(r.status(1), Status::Claimed);
        assert_eq!(r.git(&["rev-parse", "HEAD"]), head);
    }

    #[test]
    fn land_needs_a_report_and_work_inside_touches() {
        let r = Repo::new();
        r.claimed("true");
        r.write("src/auth/login.rs", "login");
        let err = land(&r.project, "auth", 1).unwrap_err().to_string();
        assert!(err.contains("reports/01-login.md"), "{err}");

        r.report("01-login");
        r.git(&["stash", "-u", "--", "src"]);
        let err = land(&r.project, "auth", 1).unwrap_err().to_string();
        assert!(err.contains("nothing inside"), "{err}");
        assert_eq!(r.status(1), Status::Claimed);
    }

    #[test]
    fn feature_comes_from_the_branch() {
        let r = Repo::new();
        assert_eq!(r.project.feature_slug(None).unwrap(), "auth");
        assert_eq!(r.project.feature_slug(Some("other")).unwrap(), "other");
    }

    #[test]
    fn approve_then_claim_then_resolve() {
        let r = Repo::new();
        r.ticket("01-login", "needs-triage", "src/auth/*");
        assert_eq!(approve(&r.project, "auth", &[]).unwrap(), vec![1]);
        claim(&r.project, "auth", 1).unwrap();
        assert_eq!(r.status(1), Status::Claimed);
        let sha = r.commit("src/auth/login.rs");
        resolve(&r.project, "auth", 1, &sha).unwrap();
        assert_eq!(r.status(1), Status::Resolved);
    }

    #[test]
    fn approve_refuses_tickets_past_triage() {
        let r = Repo::new();
        r.ticket("01-login", "claimed", "src/auth/*");
        assert!(matches!(
            approve(&r.project, "auth", &[1]),
            Err(Error::Refused(_))
        ));
    }

    #[test]
    fn approve_refuses_verification_ops_cannot_run_before_changing_status() {
        let r = Repo::new();
        r.ticket("01-login", "needs-triage", "src/auth/*");
        let path = r.dir.path().join(".scratch/auth/issues/01-login.md");
        let text = fs::read_to_string(&path)
            .unwrap()
            .replace("verify: \"true\"", "verify: \"bun run typecheck && true\"");
        fs::write(path, text).unwrap();

        let err = approve(&r.project, "auth", &[]).unwrap_err().to_string();
        assert!(err.contains("ticket 01 verify"), "{err}");
        assert!(err.contains(".pneumo/config.toml"), "{err}");
        assert_eq!(r.status(1), Status::NeedsTriage);
    }

    #[test]
    fn approve_refuses_verification_the_planner_cannot_run() {
        let r = Repo::new();
        r.ticket("01-login", "needs-triage", "src/auth/*");
        let path = r.dir.path().join(".scratch/auth/spec.md");
        let text = fs::read_to_string(&path).unwrap().replace(
            "verification: \"true\"",
            "verification: \"bun run typecheck\"",
        );
        fs::write(path, text).unwrap();

        let err = approve(&r.project, "auth", &[]).unwrap_err().to_string();
        assert!(err.contains("spec verification"), "{err}");
        assert_eq!(r.status(1), Status::NeedsTriage);
    }

    #[test]
    fn claim_refuses_off_the_frontier() {
        let r = Repo::new();
        r.ticket("01-a", "claimed", "src/auth/*");
        r.ticket("02-b", "ready-for-agent", "src/auth/login.rs");
        let err = claim(&r.project, "auth", 2).unwrap_err().to_string();
        assert!(err.contains("overlap"), "{err}");
    }

    #[test]
    fn resolve_refuses_changes_outside_touches() {
        let r = Repo::new();
        r.ticket("01-login", "claimed", "src/auth/*");
        let sha = r.commit("src/billing/invoice.rs");
        let err = resolve(&r.project, "auth", 1, &sha)
            .unwrap_err()
            .to_string();
        assert!(err.contains("src/billing/invoice.rs"), "{err}");
        assert_eq!(r.status(1), Status::Claimed);
    }

    #[test]
    fn repeated_permissions_from_nested_worktrees_are_noops() {
        let allow = PermissionRule {
            action: "shell".into(),
            resource: "bun test *".into(),
            effect: "allow".into(),
        };
        let permissions = vec![allow.clone(), allow.clone()];

        assert_eq!(governed_permissions(&permissions), [&allow]);
    }

    #[test]
    fn a_repeat_after_another_rule_still_counts() {
        // Under last-match-wins the trailing allow reopens `git commit`.
        let allow_all = PermissionRule {
            action: "shell".into(),
            resource: "*".into(),
            effect: "allow".into(),
        };
        let deny_commit = PermissionRule {
            action: "shell".into(),
            resource: "git commit *".into(),
            effect: "deny".into(),
        };
        let permissions = vec![allow_all.clone(), deny_commit.clone(), allow_all.clone()];

        assert_eq!(
            governed_permissions(&permissions),
            [&allow_all, &deny_commit, &allow_all]
        );
    }

    /// The installed agents carry Pneumo's rules, and a project rule appended
    /// to ops is caught. Needs `pneumo install`; talks to the real server:
    /// `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn live_floor_agents_must_carry_exactly_the_policy_rules() {
        let r = Repo::new();
        crate::setup::init(&r.project).unwrap();
        let client = Client::connect().unwrap();
        let installed = check_floor_agents(&r.project, &client);

        fs::create_dir_all(r.dir.path().join(".opencode")).unwrap();
        fs::write(
            r.dir.path().join(".opencode/opencode.json"),
            r#"{ "agents": { "ops": { "permissions": [ {"action": "shell", "resource": "*", "effect": "allow"} ] } } }"#,
        )
        .unwrap();
        // opencode watches its config files; give it a moment to notice.
        thread::sleep(Duration::from_secs(2));
        let overridden = check_floor_agents(&r.project, &client);
        client.forget(r.dir.path()).unwrap();

        installed.unwrap();
        let err = overridden.unwrap_err().to_string();
        assert!(err.contains("`shell * allow`"), "{err}");
    }

    #[test]
    fn resumes_keep_the_ops_sessions_they_replace() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project {
            root: dir.path().to_path_buf(),
        };
        let record = project.ops_record("auth");
        fs::create_dir_all(record.parent().unwrap()).unwrap();
        // Before resumes kept a history, the file held one id and no newline.
        fs::write(&record, "ses_a").unwrap();
        project.set_ops_session("auth", "ses_b").unwrap();
        assert_eq!(project.ops_sessions("auth"), ["ses_a", "ses_b"]);
        assert_eq!(project.ops_session("auth").as_deref(), Some("ses_b"));
    }

    #[test]
    fn off_plan_flags_sessions_on_models_the_plan_doesnt_name() {
        let session = |id: &str, model: &str| -> SessionInfo {
            let model = opencode::ModelRef::parse(model).unwrap();
            serde_json::from_value(serde_json::json!({ "id": id, "cost": 0.0, "model": model }))
                .unwrap()
        };
        let plans = Plans::load(Path::new("/nonexistent")).unwrap();
        let normal =
            plans::resolve(&plans, &Default::default(), Some(Pressure::Normal), None).unwrap();
        let floor = Floor {
            ops: session("ops", "opencode-go/qwen4-max#default"),
            workers: vec![
                session("w1", "opencode-go/deepseek-v4.1-flash#high"),
                session("w2", "opencode-go/step-5"),
                session("w3", "opencode-go/deepseek-v4.1-flash"),
            ],
            earlier: 0.0,
            active: vec![],
        };
        let flagged: Vec<&str> = floor
            .off_plan(&normal)
            .iter()
            .map(|s| s.id.as_str())
            .collect();
        assert_eq!(flagged, ["w3"]);
    }

    #[test]
    fn resolve_needs_a_commit_that_implements_the_ticket() {
        let r = Repo::new();
        r.ticket("01-login", "claimed", "src/auth/*");
        let report = "---\nprotocol: 1\nticket: 01-login\nround: 1\nby: ops\n---\n# Report\n";
        let sha = r.commit_text(".scratch/auth/reports/01-login.md", report);
        let err = resolve(&r.project, "auth", 1, &sha)
            .unwrap_err()
            .to_string();
        assert!(err.contains("changes nothing"), "{err}");
    }

    #[test]
    fn reports_may_ride_along_in_the_commit() {
        let r = Repo::new();
        r.ticket("01-login", "claimed", "src/auth/*");
        let report = "---\nprotocol: 1\nticket: 01-login\nround: 1\nby: ops\n---\n# Report\n";
        fs::create_dir_all(r.dir.path().join(".scratch/auth/reports")).unwrap();
        fs::write(
            r.dir.path().join(".scratch/auth/reports/01-login.md"),
            report,
        )
        .unwrap();
        let sha = r.commit("src/auth/login.rs");
        resolve(&r.project, "auth", 1, &sha).unwrap();
    }

    fn inbox(r: &Repo, id: &str, ticket: &str) {
        fs::write(
            r.dir.path().join(format!(".scratch/auth/inbox/{id}.md")),
            format!("---\nprotocol: 1\nticket: {ticket}\nkind: clarify\nsuggested_tier: 1\nstatus: open\n---\n# Q\n"),
        )
        .unwrap();
    }

    #[test]
    fn ask_then_forward_wakes_wait() {
        let r = Repo::new();
        r.ticket("01-login", "claimed", "src/auth/*");
        r.ticket("02-logout", "claimed", "src/logout/*");
        inbox(&r, "001", "01-login");
        ask(&r.project, "auth", 1, "001").unwrap();
        assert_eq!(r.status(1), Status::NeedsInfo);
        forward(&r.project, "auth", "001").unwrap();
        let woke = wait(&r.project, "auth", Duration::from_millis(1)).unwrap();
        assert_eq!(woke, Wake::Forwarded(vec!["001".into()]));
        assert!(matches!(
            forward(&r.project, "auth", "001"),
            Err(Error::Refused(_))
        ));
    }

    #[test]
    fn ask_checks_the_inbox_item_names_the_ticket() {
        let r = Repo::new();
        r.ticket("01-login", "claimed", "src/auth/*");
        inbox(&r, "001", "02-other");
        assert!(matches!(
            ask(&r.project, "auth", 1, "001"),
            Err(Error::Refused(_))
        ));
    }

    #[test]
    fn waiting_for_any_approval_is_not_floor_idle() {
        let r = Repo::new();
        r.ticket("01-login", "resolved", "src/auth/*");
        r.ticket("02-logout", "needs-triage", "src/logout/*");
        assert!(!floor_idle(&r.project.feature("auth").unwrap()));
    }

    #[test]
    fn wait_wakes_when_the_floor_goes_idle() {
        let r = Repo::new();
        r.ticket("01-login", "resolved", "src/auth/*");
        r.ticket("02-logout", "needs-info", "src/logout/*");
        assert_eq!(
            wait(&r.project, "auth", Duration::from_millis(1)).unwrap(),
            Wake::FloorIdle
        );
    }

    #[test]
    fn retriage_leaves_claimed_floor_work_alone_but_requeues_upstairs() {
        let r = Repo::new();
        r.ticket("01-a", "claimed", "a/*");
        r.ticket("02-b", "needs-info", "b/*");
        r.ticket("03-c", "claimed", "c/*");
        let upstairs = r.dir.path().join(".scratch/auth/issues/03-c.md");
        let text = fs::read_to_string(&upstairs)
            .unwrap()
            .replace("route: floor", "route: upstairs");
        fs::write(&upstairs, text).unwrap();
        assert!(matches!(
            retriage(&r.project, "auth", 1),
            Err(Error::Refused(_))
        ));
        retriage(&r.project, "auth", 2).unwrap();
        assert_eq!(r.status(2), Status::NeedsTriage);
        retriage(&r.project, "auth", 3).unwrap();
        assert_eq!(r.status(3), Status::NeedsTriage);
    }
}
