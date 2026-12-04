use std::fs;
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{ExitCode, Stdio};
use std::time::Duration;

use clap::{Parser, Subcommand};
use pneumo_core::commands::{self, Project, Wake};
use pneumo_core::feature::Feature;
use pneumo_core::hook::{self, Decision, HookInput};
use pneumo_core::model::Pressure;
use pneumo_core::opencode::Client;
use pneumo_core::setup::{self, Outcome, Report};

/// Pneumo: plan upstairs in Claude Code, implement on the floor in opencode.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// The feature to act on. Defaults to the checked-out pneumo/<feature> branch.
    #[arg(long, global = true)]
    feature: Option<String>,
    /// The pressure plan for floor sessions started by this command: low, normal, high or max.
    #[arg(long, global = true)]
    pressure: Option<Pressure>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Install Pneumo's opencode agents and its Claude Code plugin, once per machine.
    Install {
        /// Where the plugin's marketplace lives: a GitHub owner/repo or a local checkout.
        #[arg(long, default_value = "Shawky-dev/pneumo")]
        plugin_from: String,
    },
    /// Set up this project: templates, config, ignore rules and verify allows.
    Init,
    /// Work on features.
    Feature {
        #[command(subcommand)]
        command: FeatureCommand,
    },
    /// Start the planner in the feature's worktree.
    Up,
    /// Start the read-only web view and its HTTP API.
    View {
        /// Proxy the UI to Vite at PNEUMO_VITE_URL instead of serving the build.
        #[arg(long)]
        dev: bool,
        #[arg(long, default_value_t = 4173)]
        port: u16,
    },
    /// Show the floor's models and budget under the pressure in force.
    Models,
    /// Show the feature's tickets, frontier and inbox.
    Status,
    /// Approve needs-triage tickets: all of them, or the numbers given.
    Approve { tickets: Vec<u32> },
    /// Claim a ticket on the frontier.
    Claim { ticket: u32 },
    /// Resolve a claimed ticket with the commit that implements it.
    Resolve {
        ticket: u32,
        #[arg(long)]
        commit: String,
    },
    /// Land a claimed ticket: run its verify, commit its touches, resolve it
    /// and commit its report.
    Land { ticket: u32 },
    /// Mark a claimed ticket needs-info after writing its inbox item.
    Ask {
        ticket: u32,
        /// Inbox file stem, such as "001".
        inbox: String,
    },
    /// Answer an open inbox item; the answer goes to ops.
    Answer {
        /// Inbox file stem, such as "001".
        inbox: String,
        text: String,
    },
    /// Send an inbox item to the planner.
    Forward {
        /// Inbox file stem, such as "001".
        inbox: String,
    },
    /// Start a fresh ops session on the feature from the tracker on disk.
    Resume,
    /// Send a ticket back to needs-triage after an amendment.
    Retriage { ticket: u32 },
    /// Block until the human forwards an inbox item or the floor goes idle.
    Wait {
        /// Seconds between checks.
        #[arg(long, default_value_t = 5)]
        poll: u64,
    },
    /// Entry points for Claude Code hooks.
    Hook {
        #[command(subcommand)]
        event: HookEvent,
    },
    /// Record Claude Code's status-line usage and pass it through.
    Statusline {
        /// Command to run after recording, preserving the user's status line.
        #[arg(long)]
        wrap_file: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum FeatureCommand {
    /// Start a feature on branch pneumo/<name>, in its own worktree.
    Start { name: String },
    /// End the accepted, merged feature: unload its worktree from opencode,
    /// then remove the worktree and its branch.
    Finish,
}

#[derive(Subcommand)]
enum HookEvent {
    /// Reads PreToolUse input on stdin and prints a deny decision, or nothing.
    PreToolUse,
}

fn main() -> ExitCode {
    // Die quietly when the reader goes away (`pneumo status | head`), as
    // command-line tools do, instead of panicking on the broken pipe.
    #[cfg(unix)]
    // SAFETY: restores the default disposition before any thread starts.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let cli = Cli::parse();
    if let Command::Hook {
        event: HookEvent::PreToolUse,
    } = cli.command
    {
        return pre_tool_use();
    }
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("pneumo: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<(), commands::Error> {
    let cwd = std::env::current_dir().map_err(|e| commands::Error::Io(e.to_string()))?;
    let project = Project::discover(&cwd);
    match cli.command {
        Command::Statusline { wrap_file } => return statusline(wrap_file.as_deref()),
        Command::Install { plugin_from } => {
            print_report(&setup::install(&setup::config_home())?);
            setup::install_plugin(&plugin_from)?;
            println!("plugin pneumo installed in Claude Code (from {plugin_from})");
            return Ok(());
        }
        Command::Init => {
            print_report(&setup::init(&project)?);
            println!(
                "fill in .pneumo/conventions.md, then commit these files before `pneumo feature start`"
            );
            return Ok(());
        }
        Command::Feature {
            command: FeatureCommand::Start { name },
        } => {
            let path = setup::feature_start(&project, &name)?;
            println!("feature {name} started at {}", path.display());
            println!("run `pneumo up` to start planning");
            return Ok(());
        }
        Command::Feature {
            command: FeatureCommand::Finish,
        } => {
            let slug =
                setup::feature_finish(&project, |path| Ok(Client::connect()?.forget(path)?))?;
            println!("feature {slug} finished; its worktree and branch are gone");
            return Ok(());
        }
        Command::Up => return up(&project, cli.feature.as_deref()),
        Command::View { dev, port } => {
            let home = setup::main_checkout(&project)?;
            println!("pneumo view: http://127.0.0.1:{port}");
            if dev {
                println!("UI: http://127.0.0.1:5173 (proxied by the view server)");
            }
            return pneumo_web::serve(home, cli.feature, cli.pressure, port, dev)
                .map_err(commands::Error::Io);
        }
        Command::Models => {
            return match target(&project, cli.feature.as_deref()) {
                Ok((project, slug)) => print_models(&project, Some(&slug), cli.pressure),
                Err(_) => print_models(&project, None, cli.pressure),
            };
        }
        _ => {}
    }
    let (project, slug) = target(&project, cli.feature.as_deref())?;
    match cli.command {
        Command::Status => {
            print_status(&project.feature(&slug)?);
            print_floor(&project, &slug, cli.pressure);
        }
        Command::Approve { tickets } => {
            let approved = commands::approve(&project, &slug, &tickets)?;
            println!("approved {}", numbers(&approved));
            let handed = Client::connect()
                .map_err(commands::Error::from)
                .and_then(|client| {
                    commands::handoff(&project, &slug, &approved, cli.pressure, &client)
                });
            match handed {
                Ok(Some(session)) => println!("handed to ops ({session})"),
                Ok(None) => println!("no floor tickets; the planner dispatches upstairs ones"),
                Err(e) => eprintln!(
                    "pneumo: the tickets are approved, but the floor wasn't told: {e}\n\
                     Fix that, then run `pneumo resume`."
                ),
            }
        }
        Command::Claim { ticket } => {
            commands::claim(&project, &slug, ticket)?;
            println!("claimed {ticket:02}");
        }
        Command::Resolve { ticket, commit } => {
            commands::resolve(&project, &slug, ticket, &commit)?;
            println!("resolved {ticket:02}");
        }
        Command::Land { ticket } => {
            let landed = commands::land(&project, &slug, ticket)?;
            println!("landed {ticket:02} as {}", landed.commit);
            if !landed.left.is_empty() {
                println!("left uncommitted: {}", landed.left.join(", "));
            }
        }
        Command::Ask { ticket, inbox } => {
            commands::ask(&project, &slug, ticket, &inbox)?;
            println!("{ticket:02} needs info (inbox {inbox})");
        }
        Command::Answer { inbox, text } => {
            commands::answer(&project, &slug, &inbox, &text, &Client::connect()?)?;
            println!("answered inbox {inbox}");
        }
        Command::Resume => {
            let session = commands::resume(&project, &slug, cli.pressure, &Client::connect()?)?;
            println!("ops resumed ({session})");
        }
        Command::Forward { inbox } => {
            commands::forward(&project, &slug, &inbox)?;
            println!("forwarded inbox {inbox} to the planner");
        }
        Command::Retriage { ticket } => {
            commands::retriage(&project, &slug, ticket)?;
            println!("{ticket:02} needs triage");
        }
        Command::Wait { poll } => match commands::wait(&project, &slug, Duration::from_secs(poll))?
        {
            Wake::Forwarded(items) => println!("forwarded: inbox {}", items.join(", ")),
            Wake::FloorIdle => {
                println!("floor idle");
                print_status(&project.feature(&slug)?);
            }
        },
        Command::Hook { .. } | Command::Statusline { .. } => {
            unreachable!("handled before run")
        }
        Command::Install { .. }
        | Command::Init
        | Command::Feature { .. }
        | Command::Up
        | Command::View { .. }
        | Command::Models => {
            unreachable!("handled above")
        }
    }
    Ok(())
}

/// Replaces this process with the planner, in the feature's worktree: the
/// named feature's, the checked-out one's, or the one in flight.
fn up(project: &Project, feature: Option<&str>) -> Result<(), commands::Error> {
    let in_flight = setup::in_flight(project)?;
    let dir = match (feature, &in_flight) {
        (Some(name), Some((slug, path))) if name == slug => path.clone(),
        (Some(name), _) => {
            return Err(commands::Error::Refused(format!(
                "feature {name} has no worktree; run `pneumo feature start {name}`"
            )));
        }
        (None, _) if project.feature_slug(None).is_ok() => project.root.clone(),
        (None, Some((_, path))) => path.clone(),
        (None, None) => {
            return Err(commands::Error::Refused(
                "no feature in flight; run `pneumo feature start <name>`".into(),
            ));
        }
    };
    let mut command = std::process::Command::new("claude");
    command.args(["--agent", "pneumo:planner"]);
    if let Some(settings) = statusline_settings(&dir) {
        command.args(["--settings", &settings]);
    }
    let err = command.current_dir(&dir).exec();
    Err(commands::Error::Io(format!("claude: {err}")))
}

/// A session-only status-line override that records Claude's cost and plan
/// windows, then runs the user's existing status-line command unchanged.
fn statusline_settings(worktree: &Path) -> Option<String> {
    let config = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".claude")))?;
    let settings: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(config.join("settings.json")).ok()?).ok()?;
    let original = settings
        .pointer("/statusLine/command")
        .and_then(serde_json::Value::as_str)
        .filter(|command| !command.contains("pneumo statusline"))?;
    let local = worktree.join(".pneumo").join("local");
    fs::create_dir_all(&local).ok()?;
    let wrap = local.join("statusline-wrap");
    fs::write(&wrap, original).ok()?;
    let quoted = wrap.display().to_string().replace('\'', "'\\''");
    Some(
        serde_json::json!({
            "statusLine": {
                "type": "command",
                "command": format!("pneumo statusline --wrap-file '{quoted}'")
            }
        })
        .to_string(),
    )
}

fn statusline(wrap_file: Option<&Path>) -> Result<(), commands::Error> {
    let cwd = std::env::current_dir().map_err(|e| commands::Error::Io(e.to_string()))?;
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|e| commands::Error::Io(e.to_string()))?;
    if let Err(e) = pneumo_core::usage::record_statusline(&input, &cwd) {
        eprintln!("pneumo statusline: {e}");
    }
    if let Some(path) = wrap_file
        && let Ok(command) = fs::read_to_string(path)
    {
        let mut child = std::process::Command::new("sh")
            .arg("-c")
            .arg(command)
            .stdin(Stdio::piped())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| commands::Error::Io(format!("status line: {e}")))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(input.as_bytes())
                .map_err(|e| commands::Error::Io(e.to_string()))?;
        }
        child
            .wait()
            .map_err(|e| commands::Error::Io(e.to_string()))?;
    }
    Ok(())
}

/// Every feature command acts in the feature's worktree, so it works the same
/// from the main checkout as from inside the worktree.
fn target(project: &Project, feature: Option<&str>) -> Result<(Project, String), commands::Error> {
    setup::target(project, feature)?.ok_or_else(|| {
        commands::Error::Refused(
            "no feature in flight; run `pneumo feature start <name>` or pass --feature".into(),
        )
    })
}

fn print_report(report: &Report) {
    for (path, outcome) in &report.files {
        let what = match outcome {
            Outcome::Created => "created",
            Outcome::Updated => "updated",
            Outcome::Unchanged => "unchanged",
            Outcome::Kept => "kept (yours differs)",
        };
        println!("  {what:<20} {}", path.display());
    }
    for warning in &report.warnings {
        eprintln!("pneumo: warning: {warning}");
    }
}

fn print_status(feature: &Feature) {
    match &feature.spec {
        Some(spec) => println!(
            "{}  mode {}  verdict {}",
            feature.slug, spec.meta.mode, spec.meta.verdict
        ),
        None => println!("{}  (no spec yet)", feature.slug),
    }
    for t in &feature.tickets {
        println!(
            "  {:02} {:<28} {:<16} {}/{}",
            t.number, t.slug, t.status, t.meta.route, t.meta.tier
        );
    }
    let frontier: Vec<u32> = feature.frontier().iter().map(|t| t.number).collect();
    println!(
        "frontier: {}",
        if frontier.is_empty() {
            "empty".into()
        } else {
            numbers(&frontier)
        }
    );
    for item in &feature.inbox {
        let id = item.path.file_stem().unwrap_or_default().to_string_lossy();
        println!(
            "inbox {id}: ticket {}, {}, tier {}, {}",
            item.meta.ticket, item.meta.kind, item.meta.suggested_tier, item.meta.status
        );
    }
}

/// The floor's sessions and cost, when opencode is reachable.
fn print_floor(project: &Project, slug: &str, pressure: Option<Pressure>) {
    let floor = Client::connect()
        .map_err(commands::Error::from)
        .and_then(|client| commands::floor(project, slug, &client));
    match floor {
        Ok(Some(floor)) => {
            let state = |id: &str| {
                if floor.active.iter().any(|a| a == id) {
                    "busy"
                } else {
                    "idle"
                }
            };
            println!(
                "floor: ops {} {}, {} worker sessions ({} busy), ${:.2} so far",
                floor.ops.id,
                state(&floor.ops.id),
                floor.workers.len(),
                floor
                    .workers
                    .iter()
                    .filter(|w| state(&w.id) == "busy")
                    .count(),
                floor.cost()
            );
            if let Ok(resolved) = commands::plan(project, Some(slug), pressure) {
                for session in floor.off_plan(&resolved) {
                    let model = session.model.as_ref().map(ToString::to_string);
                    println!(
                        "  off plan: session {} ran on {}, not a {} model",
                        session.id,
                        model.as_deref().unwrap_or("?"),
                        resolved.pressure
                    );
                }
            }
        }
        Ok(None) => println!("floor: not handed off yet"),
        Err(e) => println!("floor: unknown ({e})"),
    }
}

/// The plan in force, and whether opencode can run it.
fn print_models(
    project: &Project,
    slug: Option<&str>,
    pressure: Option<Pressure>,
) -> Result<(), commands::Error> {
    let resolved = commands::plan(project, slug, pressure)?;
    println!(
        "pressure {} (from {})",
        resolved.pressure,
        resolved.source.as_str()
    );
    for (category, choice) in resolved.choices() {
        let pinned = if choice.pinned { "  (pinned)" } else { "" };
        println!("  {category:<14} {}{pinned}", choice.model);
    }
    println!(
        "  {:<14} {} verify runs per ticket",
        "budget", resolved.runs
    );
    match Client::connect().and_then(|client| client.models()) {
        Ok(catalog) => {
            let problems = pneumo_core::plans::check_catalog(&resolved, &catalog);
            if problems.is_empty() {
                println!("opencode offers every model, all paid");
            }
            for problem in problems {
                println!("  problem: {problem}");
            }
        }
        Err(e) => println!("catalog unchecked: {e}"),
    }
    Ok(())
}

fn numbers(ns: &[u32]) -> String {
    ns.iter()
        .map(|n| format!("{n:02}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Unreadable input passes: the hook runs in every session where the plugin is
/// enabled, and a broken hook must not block ordinary sessions.
fn pre_tool_use() -> ExitCode {
    let mut raw = String::new();
    if let Err(e) = std::io::stdin().read_to_string(&mut raw) {
        eprintln!("pneumo hook: can't read stdin, passing: {e}");
        return ExitCode::SUCCESS;
    }
    let input: HookInput = match serde_json::from_str(&raw) {
        Ok(input) => input,
        Err(e) => {
            eprintln!("pneumo hook: unreadable input, passing: {e}");
            return ExitCode::SUCCESS;
        }
    };
    if let Decision::Deny(reason) = hook::pre_tool_use(&input) {
        let output = serde_json::json!({
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "deny",
                "permissionDecisionReason": reason,
            }
        });
        println!("{output}");
    }
    ExitCode::SUCCESS
}
