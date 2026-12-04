//! A feature's tracker, `.scratch/<feature>/`, loaded from disk, and the
//! frontier computed from it.

use std::fs;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;

use crate::doc;
use crate::glob;
use crate::model::{InboxMeta, ReportMeta, SpecMeta, Status, TicketMeta};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path}: no frontmatter")]
    NoFrontmatter { path: PathBuf },
    #[error("{path}: frontmatter: {source}")]
    Frontmatter {
        path: PathBuf,
        source: serde_norway::Error,
    },
    #[error("{path}: no **Status:** line")]
    NoStatus { path: PathBuf },
    #[error("{path}: unknown status `{value}`")]
    UnknownStatus { path: PathBuf, value: String },
    #[error("{path}: file name must be NN-<slug>.md")]
    BadFileName { path: PathBuf },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    pub path: PathBuf,
    pub meta: SpecMeta,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ticket {
    pub number: u32,
    pub slug: String,
    pub path: PathBuf,
    pub meta: TicketMeta,
    pub status: Status,
    pub blocked_by: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub path: PathBuf,
    pub meta: ReportMeta,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InboxItem {
    pub path: PathBuf,
    pub meta: InboxMeta,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Feature {
    pub slug: String,
    pub dir: PathBuf,
    /// Absent while the feature is still being planned.
    pub spec: Option<Spec>,
    pub tickets: Vec<Ticket>,
    pub reports: Vec<Report>,
    pub inbox: Vec<InboxItem>,
}

/// A document's first `# ` heading: a ticket's `NN: Title`.
pub fn heading(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok().and_then(|text| {
        text.lines()
            .find_map(|line| line.strip_prefix("# ").map(str::trim))
            .map(str::to_string)
    })
}

/// Why a ticket can't be claimed right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaimRefusal {
    UnknownTicket(u32),
    NotReady(Status),
    BlockedBy(Vec<u32>),
    Overlaps(Vec<u32>),
}

impl Feature {
    pub fn dir(root: &Path, slug: &str) -> PathBuf {
        root.join(".scratch").join(slug)
    }

    pub fn load(root: &Path, slug: &str) -> Result<Feature, Error> {
        let dir = Feature::dir(root, slug);
        let spec_path = dir.join("spec.md");
        let spec = if spec_path.exists() {
            let meta = read_meta(&spec_path)?.0;
            Some(Spec {
                path: spec_path,
                meta,
            })
        } else {
            None
        };
        let tickets = markdown_files(&dir.join("issues"))?
            .into_iter()
            .map(load_ticket)
            .collect::<Result<_, _>>()?;
        let reports = markdown_files(&dir.join("reports"))?
            .into_iter()
            .map(|path| {
                Ok(Report {
                    meta: read_meta(&path)?.0,
                    path,
                })
            })
            .collect::<Result<_, Error>>()?;
        let inbox = markdown_files(&dir.join("inbox"))?
            .into_iter()
            .map(|path| {
                Ok(InboxItem {
                    meta: read_meta(&path)?.0,
                    path,
                })
            })
            .collect::<Result<_, Error>>()?;
        Ok(Feature {
            slug: slug.to_string(),
            dir,
            spec,
            tickets,
            reports,
            inbox,
        })
    }

    pub fn ticket(&self, number: u32) -> Option<&Ticket> {
        self.tickets.iter().find(|t| t.number == number)
    }

    /// Every ticket that `pneumo claim` would accept right now.
    pub fn frontier(&self) -> Vec<&Ticket> {
        self.tickets
            .iter()
            .filter(|t| self.check_claim(t.number).is_ok())
            .collect()
    }

    /// The frontier rule: ready, unblocked, and touching nothing a claimed
    /// ticket touches.
    pub fn check_claim(&self, number: u32) -> Result<(), ClaimRefusal> {
        let ticket = self
            .ticket(number)
            .ok_or(ClaimRefusal::UnknownTicket(number))?;
        if ticket.status != Status::ReadyForAgent {
            return Err(ClaimRefusal::NotReady(ticket.status));
        }
        let blockers: Vec<u32> = ticket
            .blocked_by
            .iter()
            .copied()
            .filter(|&n| !self.ticket(n).is_some_and(|b| b.status.is_closed()))
            .collect();
        if !blockers.is_empty() {
            return Err(ClaimRefusal::BlockedBy(blockers));
        }
        let overlaps: Vec<u32> = self
            .tickets
            .iter()
            .filter(|other| other.number != number && other.status.holds_claim())
            .filter(|other| touches_overlap(&ticket.meta.touches, &other.meta.touches))
            .map(|other| other.number)
            .collect();
        if !overlaps.is_empty() {
            return Err(ClaimRefusal::Overlaps(overlaps));
        }
        Ok(())
    }
}

impl std::fmt::Display for ClaimRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let list = |ns: &[u32]| {
            ns.iter()
                .map(|n| format!("{n:02}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        match self {
            ClaimRefusal::UnknownTicket(n) => write!(f, "there is no ticket {n:02}"),
            ClaimRefusal::NotReady(status) => write!(f, "it is {status}, not ready-for-agent"),
            ClaimRefusal::BlockedBy(ns) => write!(f, "blocked by {}", list(ns)),
            ClaimRefusal::Overlaps(ns) => {
                write!(f, "its touches overlap claimed ticket {}", list(ns))
            }
        }
    }
}

fn touches_overlap(a: &[String], b: &[String]) -> bool {
    a.iter().any(|x| b.iter().any(|y| glob::may_overlap(x, y)))
}

fn load_ticket(path: PathBuf) -> Result<Ticket, Error> {
    let (number, slug) =
        parse_file_name(&path).ok_or_else(|| Error::BadFileName { path: path.clone() })?;
    let (meta, body) = read_meta::<TicketMeta>(&path)?;
    let status_value =
        doc::field(&body, "Status").ok_or_else(|| Error::NoStatus { path: path.clone() })?;
    let status = status_value.parse().map_err(|value| Error::UnknownStatus {
        path: path.clone(),
        value,
    })?;
    let blocked_by = doc::field(&body, "Blocked by")
        .map(doc::blocked_by)
        .unwrap_or_default();
    Ok(Ticket {
        number,
        slug,
        path,
        meta,
        status,
        blocked_by,
    })
}

fn parse_file_name(path: &Path) -> Option<(u32, String)> {
    let stem = path.file_stem()?.to_str()?;
    let (number, slug) = stem.split_once('-')?;
    Some((number.parse().ok()?, slug.to_string()))
}

fn read_meta<T: DeserializeOwned>(path: &Path) -> Result<(T, String), Error> {
    let text = fs::read_to_string(path).map_err(|source| Error::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let (frontmatter, body) = doc::split(&text);
    let frontmatter = frontmatter.ok_or_else(|| Error::NoFrontmatter {
        path: path.to_path_buf(),
    })?;
    let meta = serde_norway::from_str(frontmatter).map_err(|source| Error::Frontmatter {
        path: path.to_path_buf(),
        source,
    })?;
    Ok((meta, body.to_string()))
}

/// `*.md` files in `dir`, sorted by name; empty when `dir` doesn't exist.
fn markdown_files(dir: &Path) -> Result<Vec<PathBuf>, Error> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(Error::Io {
                path: dir.to_path_buf(),
                source,
            });
        }
    };
    let mut files = Vec::new();
    for entry in entries {
        let path = entry
            .map_err(|source| Error::Io {
                path: dir.to_path_buf(),
                source,
            })?
            .path();
        if path.extension().is_some_and(|ext| ext == "md") {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Route, Tier};

    fn ticket(dir: &Path, name: &str, status: &str, blocked_by: &str, touches: &[&str]) {
        let touches: String = touches.iter().map(|t| format!("  - {t}\n")).collect();
        let text = format!(
            "---\nprotocol: 1\nroute: floor\nverify: \"cargo test\"\ntouches:\n{touches}---\n\n\
             # {name}\n\n**What to build:** x\n\n**Blocked by:** {blocked_by}\n\n**Status:** {status}\n"
        );
        fs::write(dir.join("issues").join(format!("{name}.md")), text).unwrap();
    }

    fn feature(tickets: &[(&str, &str, &str, &[&str])]) -> (tempfile::TempDir, Feature) {
        let root = tempfile::tempdir().unwrap();
        let dir = Feature::dir(root.path(), "auth");
        fs::create_dir_all(dir.join("issues")).unwrap();
        fs::write(
            dir.join("spec.md"),
            "---\nprotocol: 1\nfeature: auth\nverification: \"cargo test\"\n---\n\n## Problem Statement\n",
        )
        .unwrap();
        for (name, status, blocked_by, touches) in tickets {
            ticket(&dir, name, status, blocked_by, touches);
        }
        let feature = Feature::load(root.path(), "auth").unwrap();
        (root, feature)
    }

    #[test]
    fn loads_spec_and_tickets() {
        let (_root, f) = feature(&[(
            "01-login",
            "ready-for-agent",
            "None (can start immediately)",
            &["src/auth/*"],
        )]);
        assert_eq!(f.spec.unwrap().meta.feature, "auth");
        let t = &f.tickets[0];
        assert_eq!((t.number, t.slug.as_str()), (1, "login"));
        assert_eq!(t.meta.route, Route::Floor);
        assert_eq!(t.meta.tier, Tier::Worker);
        assert_eq!(t.status, Status::ReadyForAgent);
        assert!(t.blocked_by.is_empty());
    }

    #[test]
    fn missing_feature_dir_is_empty() {
        let root = tempfile::tempdir().unwrap();
        let f = Feature::load(root.path(), "nothing").unwrap();
        assert!(f.spec.is_none() && f.tickets.is_empty());
    }

    #[test]
    fn frontier_needs_ready_status() {
        let (_r, f) = feature(&[
            ("01-a", "needs-triage", "None", &["a/*"]),
            ("02-b", "ready-for-agent", "None", &["b/*"]),
        ]);
        assert_eq!(
            f.check_claim(1),
            Err(ClaimRefusal::NotReady(Status::NeedsTriage))
        );
        assert_eq!(
            f.frontier().iter().map(|t| t.number).collect::<Vec<_>>(),
            vec![2]
        );
    }

    #[test]
    fn open_blockers_hold_a_ticket_back() {
        let (_r, f) = feature(&[
            ("01-a", "claimed", "None", &["a/*"]),
            ("02-b", "wontfix", "None", &["b/*"]),
            ("03-c", "ready-for-agent", "01, 02", &["c/*"]),
        ]);
        assert_eq!(f.check_claim(3), Err(ClaimRefusal::BlockedBy(vec![1])));
    }

    #[test]
    fn unknown_blockers_count_as_open() {
        let (_r, f) = feature(&[("01-a", "ready-for-agent", "07", &["a/*"])]);
        assert_eq!(f.check_claim(1), Err(ClaimRefusal::BlockedBy(vec![7])));
    }

    #[test]
    fn overlapping_touches_wait_for_the_claim() {
        let (_r, f) = feature(&[
            ("01-a", "claimed", "None", &["src/schema.rs", "src/auth/*"]),
            ("02-b", "needs-info", "None", &["src/billing/*"]),
            ("03-c", "ready-for-agent", "None", &["src/auth/login.rs"]),
            (
                "04-d",
                "ready-for-agent",
                "None",
                &["src/billing/invoice.rs"],
            ),
            ("05-e", "ready-for-agent", "None", &["src/ui/*"]),
        ]);
        assert_eq!(f.check_claim(3), Err(ClaimRefusal::Overlaps(vec![1])));
        assert_eq!(f.check_claim(4), Err(ClaimRefusal::Overlaps(vec![2])));
        assert_eq!(f.check_claim(5), Ok(()));
    }

    #[test]
    fn resolved_tickets_release_their_touches() {
        let (_r, f) = feature(&[
            ("01-a", "resolved", "None", &["src/auth/*"]),
            ("02-b", "ready-for-agent", "None", &["src/auth/*"]),
        ]);
        assert_eq!(f.check_claim(2), Ok(()));
    }

    #[test]
    fn a_ticket_without_status_is_an_error() {
        let root = tempfile::tempdir().unwrap();
        let issues = Feature::dir(root.path(), "f").join("issues");
        fs::create_dir_all(&issues).unwrap();
        fs::write(
            issues.join("01-a.md"),
            "---\nprotocol: 1\nroute: floor\nverify: x\ntouches: []\n---\n# 01: A\n",
        )
        .unwrap();
        assert!(matches!(
            Feature::load(root.path(), "f"),
            Err(Error::NoStatus { .. })
        ));
    }
}
