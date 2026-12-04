//! The few git facts Pneumo needs, read through the `git` command.

use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, thiserror::Error)]
#[error("git {args}: {message}")]
pub struct Error {
    args: String,
    message: String,
}

fn git(root: &Path, args: &[&str]) -> Result<String, Error> {
    git_raw(root, args).map(|out| out.trim().to_string())
}

/// `git`'s stdout as is: porcelain formats start with significant spaces.
fn git_raw(root: &Path, args: &[&str]) -> Result<String, Error> {
    let error = |message: String| Error {
        args: args.join(" "),
        message,
    };
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .map_err(|e| error(e.to_string()))?;
    if !output.status.success() {
        return Err(error(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The nearest ancestor of `dir` holding `.git` (a directory, or a file in a
/// worktree); `dir` itself when there is none.
pub fn project_root(dir: &Path) -> PathBuf {
    let dir = crate::normalize(dir);
    dir.ancestors()
        .find(|d| d.join(".git").exists())
        .unwrap_or(&dir)
        .to_path_buf()
}

/// The checked-out branch, or `None` on a detached HEAD or outside a repo.
pub fn current_branch(root: &Path) -> Result<Option<String>, Error> {
    // symbolic-ref also works on a branch with no commits yet; it fails
    // quietly on a detached HEAD.
    Ok(git(root, &["symbolic-ref", "--short", "-q", "HEAD"]).ok())
}

/// The files `commit` changed, relative to the repository root.
pub fn changed_files(root: &Path, commit: &str) -> Result<Vec<String>, Error> {
    let out = git(
        root,
        &[
            "diff-tree",
            "--no-commit-id",
            "--name-only",
            "-r",
            "--root",
            commit,
        ],
    )?;
    Ok(out.lines().map(str::to_string).collect())
}

/// Files with uncommitted changes, tracked or not, relative to the
/// repository root. A rename lists its new path.
pub fn dirty_files(root: &Path) -> Result<Vec<String>, Error> {
    let out = git_raw(root, &["status", "--porcelain=v1", "-z", "-uall"])?;
    let mut files = Vec::new();
    let mut entries = out.split('\0').filter(|e| !e.is_empty());
    while let Some(entry) = entries.next() {
        let (code, path) = entry.split_at(3.min(entry.len()));
        files.push(path.to_string());
        if code.starts_with('R') || code.starts_with('C') {
            entries.next();
        }
    }
    Ok(files)
}

/// Commits exactly `paths` (added, changed or deleted), leaving every other
/// change alone, and returns the new commit's SHA.
pub fn commit_paths(root: &Path, paths: &[String], message: &str) -> Result<String, Error> {
    let mut add = vec!["add", "-A", "--"];
    add.extend(paths.iter().map(String::as_str));
    git(root, &add)?;
    let mut commit = vec!["commit", "-q", "-m", message, "--only", "--"];
    commit.extend(paths.iter().map(String::as_str));
    git(root, &commit)?;
    git(root, &["rev-parse", "HEAD"])
}

/// `git show --stat --patch` of `commit`, cut at `max` bytes.
pub fn show(root: &Path, commit: &str, max: usize) -> Result<String, Error> {
    let mut out = git_raw(
        root,
        &["show", "--stat", "--patch", "--format=%h %s%n", commit],
    )?;
    if out.len() > max {
        let mut cut = max;
        while !out.is_char_boundary(cut) {
            cut -= 1;
        }
        out.truncate(cut);
        out.push_str("\n… diff cut here\n");
    }
    Ok(out)
}

/// Whether git ignores `path` (project-relative; it needn't exist).
pub fn is_ignored(root: &Path, path: &str) -> bool {
    git(root, &["check-ignore", "-q", "--no-index", path]).is_ok()
}

/// Whether `path` is committed at HEAD.
pub fn in_head(root: &Path, path: &str) -> bool {
    git(root, &["cat-file", "-e", &format!("HEAD:{path}")]).is_ok()
}

/// Whether `commit` is already in `HEAD`'s history.
pub fn is_merged(root: &Path, commit: &str) -> bool {
    git(root, &["merge-base", "--is-ancestor", commit, "HEAD"]).is_ok()
}

pub fn remove_worktree(root: &Path, path: &Path) -> Result<(), Error> {
    git(root, &["worktree", "remove", &path.to_string_lossy()]).map(drop)
}

/// Deletes a branch that is already merged; git refuses an unmerged one.
pub fn delete_branch(root: &Path, branch: &str) -> Result<(), Error> {
    git(root, &["branch", "-d", branch]).map(drop)
}

pub fn branch_exists(root: &Path, branch: &str) -> bool {
    git(
        root,
        &[
            "rev-parse",
            "--verify",
            "-q",
            &format!("refs/heads/{branch}"),
        ],
    )
    .is_ok()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worktree {
    pub path: PathBuf,
    /// The checked-out branch, without `refs/heads/`; `None` when detached.
    pub branch: Option<String>,
}

/// Every worktree of the repository, the main one first.
pub fn worktrees(root: &Path) -> Result<Vec<Worktree>, Error> {
    let out = git(root, &["worktree", "list", "--porcelain"])?;
    Ok(out
        .split("\n\n")
        .filter_map(|block| {
            let path = block.lines().find_map(|l| l.strip_prefix("worktree "))?;
            let branch = block
                .lines()
                .find_map(|l| l.strip_prefix("branch refs/heads/"))
                .map(str::to_string);
            Some(Worktree {
                path: PathBuf::from(path),
                branch,
            })
        })
        .collect())
}

/// Checks out `branch` at `path` in a new worktree, creating the branch from
/// HEAD when it doesn't exist yet.
pub fn add_worktree(root: &Path, path: &Path, branch: &str) -> Result<(), Error> {
    let path = path.to_string_lossy();
    if branch_exists(root, branch) {
        git(root, &["worktree", "add", "-q", &path, branch])
    } else {
        git(root, &["worktree", "add", "-q", "-b", branch, &path])
    }
    .map(drop)
}
