//! Writes to the tracker. `pneumo` is the only writer of ticket `**Status:**`
//! lines and inbox `status:` fields; every write happens under one lock, so
//! two managers claiming at once can't both win.

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use crate::doc;
use crate::model::{InboxStatus, Status};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path}: no line to rewrite: {what}")]
    NoLine { path: PathBuf, what: &'static str },
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// An exclusive lock on the project's tracker, held until dropped.
pub struct Lock(#[allow(dead_code)] File);

impl Lock {
    pub fn acquire(root: &Path) -> Result<Lock, Error> {
        let dir = root.join(".pneumo").join("local");
        fs::create_dir_all(&dir).map_err(io(&dir))?;
        let path = dir.join("tracker.lock");
        let file = File::create(&path).map_err(io(&path))?;
        file.lock().map_err(io(&path))?;
        Ok(Lock(file))
    }
}

/// Rewrites the ticket's `**Status:**` line, keeping its style.
pub fn set_ticket_status(path: &Path, status: Status) -> Result<(), Error> {
    rewrite(path, "**Status:** line", |text| {
        let body = doc::split(text).1;
        let head = &text[..text.len() - body.len()];
        let mut found = false;
        let body: String = body
            .split_inclusive('\n')
            .map(|line| {
                if found || doc::field(line, "Status").is_none() {
                    return line.to_string();
                }
                found = true;
                let indent = &line[..line.len() - line.trim_start().len()];
                let label = if line.trim_start().starts_with("**") {
                    "**Status:**"
                } else {
                    "Status:"
                };
                let newline = if line.ends_with('\n') { "\n" } else { "" };
                format!("{indent}{label} {status}{newline}")
            })
            .collect();
        found.then(|| format!("{head}{body}"))
    })
}

/// Rewrites the `status:` field of an inbox item's frontmatter.
pub fn set_inbox_status(path: &Path, status: InboxStatus) -> Result<(), Error> {
    let value = status.as_str();
    rewrite(path, "frontmatter status:", |text| {
        let (frontmatter, body) = doc::split(text);
        let frontmatter = frontmatter?;
        let mut found = false;
        let rewritten: String = frontmatter
            .split_inclusive('\n')
            .map(|line| {
                if found || !line.starts_with("status:") {
                    return line.to_string();
                }
                found = true;
                let comment = line
                    .find('#')
                    .map(|i| format!("  {}", line[i..].trim_end()))
                    .unwrap_or_default();
                format!("status: {value}{comment}\n")
            })
            .collect();
        found.then(|| format!("---\n{rewritten}---\n{body}"))
    })
}

/// Rewrites the `commit:` field of a report's frontmatter.
pub fn set_report_commit(path: &Path, commit: &str) -> Result<(), Error> {
    rewrite(path, "frontmatter commit:", |text| {
        let (frontmatter, body) = doc::split(text);
        let frontmatter = frontmatter?;
        let mut found = false;
        let rewritten: String = frontmatter
            .split_inclusive('\n')
            .map(|line| {
                if found || !line.starts_with("commit:") {
                    return line.to_string();
                }
                found = true;
                format!("commit: {commit}\n")
            })
            .collect();
        found.then(|| format!("---\n{rewritten}---\n{body}"))
    })
}

fn rewrite(
    path: &Path,
    what: &'static str,
    f: impl FnOnce(&str) -> Option<String>,
) -> Result<(), Error> {
    let text = fs::read_to_string(path).map_err(io(path))?;
    let new = f(&text).ok_or_else(|| Error::NoLine {
        path: path.to_path_buf(),
        what,
    })?;
    fs::write(path, new).map_err(io(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_only_the_status_line() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("01-a.md");
        let text = "---\nroute: floor\n---\n\n# 01: A\n\n**Blocked by:** None\n\n**Status:** ready-for-agent\n\n- [ ] Status: unrelated\n";
        fs::write(&path, text).unwrap();
        set_ticket_status(&path, Status::Claimed).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            text.replace("**Status:** ready-for-agent", "**Status:** claimed")
        );
    }

    #[test]
    fn a_ticket_without_status_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("01-a.md");
        fs::write(&path, "---\nroute: floor\n---\n# 01: A\n").unwrap();
        assert!(matches!(
            set_ticket_status(&path, Status::Claimed),
            Err(Error::NoLine { .. })
        ));
    }

    #[test]
    fn rewrites_inbox_status_and_keeps_its_comment() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("001.md");
        fs::write(
            &path,
            "---\nprotocol: 1\nstatus: open   # open | answered | forwarded\n---\n\n# Q\n",
        )
        .unwrap();
        set_inbox_status(&path, InboxStatus::Forwarded).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "---\nprotocol: 1\nstatus: forwarded  # open | answered | forwarded\n---\n\n# Q\n"
        );
    }

    #[test]
    fn locks_can_be_taken_in_turn() {
        let root = tempfile::tempdir().unwrap();
        drop(Lock::acquire(root.path()).unwrap());
        drop(Lock::acquire(root.path()).unwrap());
    }
}
