//! Setting Pneumo up: once per machine (`install`), once per project
//! (`init`), once per feature (`feature start`). The files Pneumo installs
//! are compiled into the binary, so it needs no checkout of this repo.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Map, Value, json};

use crate::commands::{Error, Project};
use crate::config::ProjectConfig;
use crate::git;

/// opencode agents, by name.
pub const AGENTS: [(&str, &str); 3] = [
    ("ops", include_str!("../../../opencode/agents/ops.md")),
    ("worker", include_str!("../../../opencode/agents/worker.md")),
    (
        "worker-strong",
        include_str!("../../../opencode/agents/worker-strong.md"),
    ),
];

pub const PROTOCOL: &str = include_str!("../../../PROTOCOL.md");

/// Templates, by file name.
pub const TEMPLATES: [(&str, &str); 5] = [
    ("spec.md", include_str!("../../../templates/spec.md")),
    ("ticket.md", include_str!("../../../templates/ticket.md")),
    ("report.md", include_str!("../../../templates/report.md")),
    ("inbox.md", include_str!("../../../templates/inbox.md")),
    (
        "conventions.md",
        include_str!("../../../templates/conventions.md"),
    ),
];

const CONFIG: &str = "\
# Commands ops and the planner may run to verify tickets, as opencode shell
# patterns: \"npm test *\" also matches a bare \"npm test\".
# Run `pneumo init` again after changing this list.
verify_commands = []
";

/// Where worktrees go, inside the main checkout's machine-local folder.
const WORKTREES: &str = ".pneumo/local/worktrees";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Created,
    Updated,
    Unchanged,
    /// Already there and different; the project's copy wins.
    Kept,
}

#[derive(Debug, Default)]
pub struct Report {
    pub files: Vec<(PathBuf, Outcome)>,
    pub warnings: Vec<String>,
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |e| Error::Io(format!("{}: {e}", path.display()))
}

/// Writes `text` to `path`; when the file exists and differs, `replace`
/// decides whether it's overwritten (`Updated`) or left alone (`Kept`).
fn write(path: &Path, text: &str, replace: bool) -> Result<Outcome, Error> {
    let outcome = match fs::read_to_string(path) {
        Ok(existing) if existing == text => return Ok(Outcome::Unchanged),
        Ok(_) if !replace => return Ok(Outcome::Kept),
        Ok(_) => Outcome::Updated,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Outcome::Created,
        Err(e) => return Err(io(path)(e)),
    };
    fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).map_err(io(path))?;
    fs::write(path, text).map_err(io(path))?;
    Ok(outcome)
}

/// `$XDG_CONFIG_HOME`, or `~/.config`.
pub fn config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_default()
}

/// Installs the opencode agents and `PROTOCOL.md` under `config_home`. An
/// agent file of the same name that isn't Pneumo's is refused, not replaced.
pub fn install(config_home: &Path) -> Result<Report, Error> {
    let opencode = config_home.join("opencode");
    let mut report = Report::default();
    for (name, text) in AGENTS {
        let path = opencode.join("agents").join(format!("{name}.md"));
        if let Ok(existing) = fs::read_to_string(&path)
            && existing != text
            && !existing
                .lines()
                .any(|line| line.starts_with("description: Pneumo"))
        {
            return Err(Error::Refused(format!(
                "{} is an opencode agent that isn't Pneumo's; rename or remove it, then install again",
                path.display()
            )));
        }
        report.files.push((path.clone(), write(&path, text, true)?));
    }
    let path = opencode.join("pneumo").join("PROTOCOL.md");
    report
        .files
        .push((path.clone(), write(&path, PROTOCOL, true)?));
    Ok(report)
}

/// Adds this repo's marketplace to Claude Code and installs the plugin from
/// it. `source` is a GitHub `owner/repo` or a local checkout.
pub fn install_plugin(source: &str) -> Result<(), Error> {
    let claude = |args: &[&str]| -> Result<String, Error> {
        let output = Command::new("claude")
            .args(args)
            .output()
            .map_err(|e| Error::Io(format!("claude: {e}")))?;
        let text = String::from_utf8_lossy(&output.stdout).to_string()
            + &String::from_utf8_lossy(&output.stderr);
        if output.status.success() {
            Ok(text)
        } else {
            Err(Error::Refused(format!(
                "claude {}: {}",
                args.join(" "),
                text.trim()
            )))
        }
    };
    if let Err(e) = claude(&["plugin", "marketplace", "add", source])
        && !e.to_string().contains("already")
    {
        return Err(e);
    }
    claude(&["plugin", "install", "pneumo@pneumo"]).map(drop)
}

/// Sets the project up: templates, conventions, config, ignore rules and the
/// verify-command allows for ops. Safe to run again; it keeps the project's
/// own edits to templates, conventions and config.
pub fn init(project: &Project) -> Result<Report, Error> {
    let root = &project.root;
    let mut report = Report::default();
    for (name, text) in TEMPLATES {
        let path = root.join(".pneumo").join("templates").join(name);
        report
            .files
            .push((path.clone(), write(&path, text, false)?));
    }
    let conventions = root.join(".pneumo").join("conventions.md");
    let template = TEMPLATES[4].1;
    report
        .files
        .push((conventions.clone(), write(&conventions, template, false)?));
    let config = ProjectConfig::path(root);
    report
        .files
        .push((config.clone(), write(&config, CONFIG, false)?));

    if !git::is_ignored(root, ".pneumo/local/tracker.lock") {
        let path = root.join(".gitignore");
        let mut text = fs::read_to_string(&path).unwrap_or_default();
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(".pneumo/local/\n");
        report
            .files
            .push((path.clone(), write(&path, &text, true)?));
    }
    if git::is_ignored(root, ".scratch/feature/spec.md") {
        report.warnings.push(
            "git ignores .scratch/; the tracker must be committed on feature branches, so unignore it"
                .into(),
        );
    }

    let verify = ProjectConfig::load(root)
        .map_err(|e| Error::Io(e.to_string()))?
        .verify_commands;
    if let Some(written) = sync_verify_allows(root, &verify)? {
        report.files.push(written);
    }
    Ok(report)
}

/// Sets `agents.ops.permissions` in `.opencode/opencode.json` to one shell
/// allow per verify command, keeping everything else in the file. A
/// permissions-only entry merges with the global agent; an agent file with no
/// body would replace its prompt with an empty one.
fn sync_verify_allows(root: &Path, verify: &[String]) -> Result<Option<(PathBuf, Outcome)>, Error> {
    let path = root.join(".opencode").join("opencode.json");
    let existing = match fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(io(&path)(e)),
    };
    if existing.is_none() && verify.is_empty() {
        return Ok(None);
    }
    let mut config: Map<String, Value> = match &existing {
        Some(text) => serde_json::from_str(text).map_err(|e| {
            Error::Refused(format!(
                "{}: {e}; pneumo edits it as plain JSON",
                path.display()
            ))
        })?,
        None => Map::new(),
    };
    let agents = config
        .entry("agents")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| Error::Refused(format!("{}: `agents` isn't an object", path.display())))?;
    let ops = agents
        .entry("ops")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| {
            Error::Refused(format!("{}: `agents.ops` isn't an object", path.display()))
        })?;
    if verify.is_empty() {
        ops.remove("permissions");
    } else {
        let allows: Vec<Value> = verify
            .iter()
            .map(|cmd| json!({ "action": "shell", "resource": cmd, "effect": "allow" }))
            .collect();
        ops.insert("permissions".into(), Value::Array(allows));
    }
    if ops.is_empty() {
        agents.remove("ops");
    }
    if agents.is_empty() {
        config.remove("agents");
    }
    let text = serde_json::to_string_pretty(&config).expect("JSON values serialize") + "\n";
    Ok(Some((path.clone(), write(&path, &text, true)?)))
}

/// The feature in flight: its name and worktree, if any.
pub fn in_flight(project: &Project) -> Result<Option<(String, PathBuf)>, Error> {
    Ok(git::worktrees(&project.root)?.into_iter().find_map(|w| {
        let slug = w.branch?.strip_prefix("pneumo/")?.to_string();
        Some((slug, w.path))
    }))
}

/// The main checkout: the first worktree git lists.
pub fn main_checkout(project: &Project) -> Result<Project, Error> {
    let root = git::worktrees(&project.root)?
        .into_iter()
        .next()
        .map_or_else(|| project.root.clone(), |w| w.path);
    Ok(Project { root })
}

/// The feature a command acts on and the checkout it lives in: the named
/// feature, the checked-out `pneumo/<feature>` branch, or the one in flight.
/// `None` when there is none of those.
pub fn target(
    project: &Project,
    feature: Option<&str>,
) -> Result<Option<(Project, String)>, Error> {
    let in_flight = in_flight(project)?;
    if let Some(name) = feature {
        if let Some((slug, path)) = &in_flight
            && slug == name
        {
            return Ok(Some((Project { root: path.clone() }, slug.clone())));
        }
        return Ok(Some((project.clone(), name.to_string())));
    }
    if let Ok(slug) = project.feature_slug(None) {
        return Ok(Some((project.clone(), slug)));
    }
    Ok(in_flight.map(|(slug, path)| (Project { root: path }, slug)))
}

/// Starts a feature: branch `pneumo/<slug>` in its own worktree, with an
/// empty tracker. Returns the worktree's path.
pub fn feature_start(project: &Project, slug: &str) -> Result<PathBuf, Error> {
    let valid = !slug.is_empty()
        && slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !valid {
        return Err(Error::Refused(format!(
            "`{slug}`: a feature name is lowercase letters, digits and dashes"
        )));
    }
    if let Some((current, path)) = in_flight(project)? {
        return Err(Error::Refused(format!(
            "feature `{current}` is in flight at {}; one feature at a time",
            path.display()
        )));
    }
    if !git::in_head(&project.root, ".pneumo/config.toml") {
        return Err(Error::Refused(
            "the worktree checks out HEAD, which has no .pneumo/config.toml; \
             run `pneumo init` and commit what it writes"
                .into(),
        ));
    }
    let main = main_checkout(project)?.root;
    let conventions =
        fs::read_to_string(main.join(".pneumo").join("conventions.md")).unwrap_or_default();
    let unfilled = placeholders(TEMPLATES[4].1)
        .into_iter()
        .filter(|p| conventions.contains(p))
        .collect::<Vec<_>>();
    if !unfilled.is_empty() {
        return Err(Error::Refused(format!(
            ".pneumo/conventions.md still has {}; every worker reads it, so fill it in and commit it",
            unfilled.join(", ")
        )));
    }
    let path = main.join(WORKTREES).join(slug);
    git::add_worktree(&project.root, &path, &format!("pneumo/{slug}"))?;
    for dir in ["issues", "reports", "inbox"] {
        let dir = path.join(".scratch").join(slug).join(dir);
        fs::create_dir_all(&dir).map_err(io(&dir))?;
    }
    Ok(path)
}

/// Ends the feature in flight once it is accepted, committed and merged:
/// `forget` unloads its worktree from opencode first, because a deleted
/// directory the server still holds breaks its config reload for every
/// project. Then the worktree and its merged branch go. Returns the feature.
pub fn feature_finish(
    project: &Project,
    forget: impl FnOnce(&Path) -> Result<(), Error>,
) -> Result<String, Error> {
    let main = main_checkout(project)?;
    let Some((slug, path)) = in_flight(&main)? else {
        return Err(Error::Refused("no feature in flight".into()));
    };
    let feature = Project { root: path.clone() }.feature(&slug)?;
    let verdict = feature
        .spec
        .as_ref()
        .map_or("pending", |s| s.meta.verdict.as_str());
    if verdict != "accepted" {
        return Err(Error::Refused(format!(
            "{slug}'s verdict is {verdict}; finish it once the planner accepts it"
        )));
    }
    let dirty = git::dirty_files(&path)?;
    if !dirty.is_empty() {
        return Err(Error::Refused(format!(
            "{slug} has uncommitted changes ({}); commit the final tracker first",
            dirty.join(", ")
        )));
    }
    let branch = format!("pneumo/{slug}");
    if !git::is_merged(&main.root, &branch) {
        return Err(Error::Refused(format!(
            "{branch} isn't merged into the main checkout yet; merge it first"
        )));
    }
    forget(&path)?;
    git::remove_worktree(&main.root, &path)?;
    git::delete_branch(&main.root, &branch)?;
    Ok(slug)
}

/// The `<...>` blanks a template leaves for the project to fill.
fn placeholders(template: &str) -> Vec<&str> {
    let mut found: Vec<&str> = template
        .match_indices('<')
        .filter_map(|(start, _)| {
            let end = start + template[start..].find('>')?;
            Some(&template[start..=end])
        })
        .filter(|p| !p.contains('\n'))
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn repo() -> (tempfile::TempDir, Project) {
        let dir = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            assert!(
                Command::new("git")
                    .arg("-C")
                    .arg(dir.path())
                    .args(args)
                    .output()
                    .unwrap()
                    .status
                    .success(),
                "git {args:?}"
            )
        };
        git(&["init", "-q", "-b", "main"]);
        git(&["config", "user.email", "t@t"]);
        git(&["config", "user.name", "t"]);
        git(&["commit", "-q", "--allow-empty", "-m", "init"]);
        let project = Project::discover(dir.path());
        (dir, project)
    }

    fn commit_all(root: &Path) {
        for args in [&["add", "-A"][..], &["commit", "-q", "-m", "pneumo init"]] {
            let ok = Command::new("git")
                .arg("-C")
                .arg(root)
                .args(args)
                .status()
                .unwrap()
                .success();
            assert!(ok);
        }
    }

    fn outcome(report: &Report, relative: &str) -> Option<Outcome> {
        report
            .files
            .iter()
            .find(|(path, _)| path.ends_with(relative))
            .map(|(_, o)| *o)
    }

    #[test]
    fn install_writes_agents_and_protocol_and_reruns_cleanly() {
        let home = tempfile::tempdir().unwrap();
        let first = install(home.path()).unwrap();
        assert_eq!(outcome(&first, "agents/ops.md"), Some(Outcome::Created));
        assert_eq!(
            outcome(&first, "pneumo/PROTOCOL.md"),
            Some(Outcome::Created)
        );
        let again = install(home.path()).unwrap();
        assert!(again.files.iter().all(|(_, o)| *o == Outcome::Unchanged));
    }

    #[test]
    fn install_refuses_to_replace_someone_elses_agent() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("opencode/agents/ops.md");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "---\ndescription: my own ops\n---\nmine\n").unwrap();
        let err = install(home.path()).unwrap_err().to_string();
        assert!(err.contains("isn't Pneumo's"), "{err}");
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "---\ndescription: my own ops\n---\nmine\n"
        );
    }

    #[test]
    fn init_sets_up_the_project_and_keeps_local_edits() {
        let (dir, project) = repo();
        let report = init(&project).unwrap();
        assert_eq!(
            outcome(&report, ".pneumo/templates/ticket.md"),
            Some(Outcome::Created)
        );
        assert_eq!(outcome(&report, ".gitignore"), Some(Outcome::Created));
        assert!(git::is_ignored(dir.path(), ".pneumo/local/tracker.lock"));
        assert!(!dir.path().join(".opencode/opencode.json").exists());

        fs::write(dir.path().join(".pneumo/conventions.md"), "ours\n").unwrap();
        let again = init(&project).unwrap();
        assert_eq!(
            outcome(&again, ".pneumo/conventions.md"),
            Some(Outcome::Kept)
        );
        assert_eq!(outcome(&again, ".gitignore"), None);
    }

    #[test]
    fn init_writes_verify_allows_for_ops_and_keeps_other_settings() {
        let (dir, project) = repo();
        fs::create_dir_all(dir.path().join(".pneumo")).unwrap();
        fs::write(
            dir.path().join(".pneumo/config.toml"),
            "verify_commands = [\"npm test *\"]\n",
        )
        .unwrap();
        fs::create_dir_all(dir.path().join(".opencode")).unwrap();
        fs::write(
            dir.path().join(".opencode/opencode.json"),
            r#"{"theme": "dark", "agents": {"ops": {"model": "opencode-go/step-5"}}}"#,
        )
        .unwrap();
        init(&project).unwrap();
        let written: Value = serde_json::from_str(
            &fs::read_to_string(dir.path().join(".opencode/opencode.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            written,
            json!({
                "theme": "dark",
                "agents": { "ops": {
                    "model": "opencode-go/step-5",
                    "permissions": [{ "action": "shell", "resource": "npm test *", "effect": "allow" }],
                }},
            })
        );

        fs::write(
            dir.path().join(".pneumo/config.toml"),
            "verify_commands = []\n",
        )
        .unwrap();
        init(&project).unwrap();
        let written: Value = serde_json::from_str(
            &fs::read_to_string(dir.path().join(".opencode/opencode.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            written,
            json!({ "theme": "dark", "agents": { "ops": { "model": "opencode-go/step-5" } } })
        );
    }

    #[test]
    fn init_warns_when_scratch_is_ignored() {
        let (dir, project) = repo();
        fs::write(dir.path().join(".gitignore"), ".scratch/\n").unwrap();
        let report = init(&project).unwrap();
        assert!(report.warnings.iter().any(|w| w.contains(".scratch/")));
    }

    #[test]
    fn feature_start_needs_init_committed_and_allows_one_feature() {
        let (dir, project) = repo();
        let err = feature_start(&project, "auth").unwrap_err().to_string();
        assert!(err.contains("pneumo init"), "{err}");
        assert!(target(&project, None).unwrap().is_none());

        init(&project).unwrap();
        commit_all(dir.path());
        let err = feature_start(&project, "auth").unwrap_err().to_string();
        assert!(
            err.contains("<command>") && err.contains("conventions.md"),
            "{err}"
        );
        fs::write(
            dir.path().join(".pneumo/conventions.md"),
            "# Conventions\n\n- Test: `cargo test`\n",
        )
        .unwrap();
        commit_all(dir.path());
        let path = feature_start(&project, "auth").unwrap();
        let (found, slug) = target(&project, None).unwrap().unwrap();
        assert_eq!(
            (found.root.as_path(), slug.as_str()),
            (path.as_path(), "auth")
        );
        let (_, slug) = target(&Project { root: path.clone() }, None)
            .unwrap()
            .unwrap();
        assert_eq!(slug, "auth");
        assert_eq!(main_checkout(&found).unwrap().root, project.root);
        assert!(path.ends_with(".pneumo/local/worktrees/auth"));
        assert!(path.join(".scratch/auth/issues").is_dir());
        assert_eq!(
            git::current_branch(&path).unwrap().as_deref(),
            Some("pneumo/auth")
        );
        assert_eq!(
            in_flight(&project)
                .unwrap()
                .map(|(slug, _)| slug)
                .as_deref(),
            Some("auth")
        );
        let status = Command::new("git")
            .arg("-C")
            .arg(dir.path())
            .args(["status", "--porcelain"])
            .output()
            .unwrap();
        assert!(
            status.stdout.is_empty(),
            "the worktree shows up in the main checkout"
        );

        let err = feature_start(&project, "billing").unwrap_err().to_string();
        assert!(err.contains("`auth` is in flight"), "{err}");

        let mut forgotten = Vec::new();
        let mut finish = || {
            feature_finish(&project, |p| {
                forgotten.push(p.to_path_buf());
                Ok(())
            })
            .map_err(|e| e.to_string())
        };
        let spec = path.join(".scratch/auth/spec.md");
        assert!(finish().unwrap_err().contains("verdict is pending"));
        fs::write(
            &spec,
            "---\nprotocol: 1\nfeature: auth\nverification: \"true\"\nverdict: accepted\n---\n",
        )
        .unwrap();
        assert!(finish().unwrap_err().contains("commit the final tracker"));
        commit_all(&path);
        assert!(finish().unwrap_err().contains("merge it first"));
        let merge = Command::new("git")
            .arg("-C")
            .arg(dir.path())
            .args(["merge", "-q", "pneumo/auth"])
            .status()
            .unwrap();
        assert!(merge.success());
        // Session records live in the worktree, ignored by git.
        fs::create_dir_all(path.join(".pneumo/local/ops")).unwrap();
        fs::write(path.join(".pneumo/local/ops/auth"), "ses_a\n").unwrap();
        assert_eq!(finish().unwrap(), "auth");
        assert_eq!(forgotten, std::slice::from_ref(&path));
        assert!(!path.exists());
        assert!(in_flight(&project).unwrap().is_none());
        assert!(!git::branch_exists(dir.path(), "pneumo/auth"));
        let err = feature_start(&project, "Bad Name").unwrap_err().to_string();
        assert!(err.contains("lowercase"), "{err}");
    }
}
