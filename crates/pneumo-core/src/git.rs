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
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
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
