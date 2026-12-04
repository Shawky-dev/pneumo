use std::io::Read;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use pneumo_core::hook::{self, Decision, HookInput};

/// Pneumo: plan upstairs in Claude Code, implement on the floor in opencode.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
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
    match Cli::parse().command {
        Command::Hook {
            event: HookEvent::PreToolUse,
        } => pre_tool_use(),
    }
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
