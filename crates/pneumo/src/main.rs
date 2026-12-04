use std::io::Read;
use std::process::ExitCode;
use std::time::Duration;

use clap::{Parser, Subcommand};
use pneumo_core::commands::{self, Project, Wake};
use pneumo_core::feature::Feature;
use pneumo_core::hook::{self, Decision, HookInput};

/// Pneumo: plan upstairs in Claude Code, implement on the floor in opencode.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// The feature to act on. Defaults to the checked-out pneumo/<feature> branch.
    #[arg(long, global = true)]
    feature: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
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
    /// Mark a claimed ticket needs-info after writing its inbox item.
    Ask { ticket: u32, inbox: String },
    /// Send an inbox item to the planner.
    Forward { inbox: String },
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
}

#[derive(Subcommand)]
enum HookEvent {
    /// Reads PreToolUse input on stdin and prints a deny decision, or nothing.
    PreToolUse,
}

fn main() -> ExitCode {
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
    let slug = project.feature_slug(cli.feature.as_deref())?;
    match cli.command {
        Command::Status => print_status(&project.feature(&slug)?),
        Command::Approve { tickets } => {
            let approved = commands::approve(&project, &slug, &tickets)?;
            println!("approved {}", numbers(&approved));
        }
        Command::Claim { ticket } => {
            commands::claim(&project, &slug, ticket)?;
            println!("claimed {ticket:02}");
        }
        Command::Resolve { ticket, commit } => {
            commands::resolve(&project, &slug, ticket, &commit)?;
            println!("resolved {ticket:02}");
        }
        Command::Ask { ticket, inbox } => {
            commands::ask(&project, &slug, ticket, &inbox)?;
            println!("{ticket:02} needs info (inbox {inbox})");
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
        Command::Hook { .. } => unreachable!("handled before run"),
    }
    Ok(())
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
