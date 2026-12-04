//! The machine-read fields of Pneumo's tracker documents. The field names and
//! values match `templates/` exactly; `PROTOCOL.md` is their source of truth.

use std::fmt;
use std::str::FromStr;

use serde::Deserialize;

/// A ticket's status, in Matt Pocock's triage vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    NeedsTriage,
    ReadyForAgent,
    Claimed,
    NeedsInfo,
    Resolved,
    Wontfix,
}

impl Status {
    pub const ALL: [Status; 6] = [
        Status::NeedsTriage,
        Status::ReadyForAgent,
        Status::Claimed,
        Status::NeedsInfo,
        Status::Resolved,
        Status::Wontfix,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Status::NeedsTriage => "needs-triage",
            Status::ReadyForAgent => "ready-for-agent",
            Status::Claimed => "claimed",
            Status::NeedsInfo => "needs-info",
            Status::Resolved => "resolved",
            Status::Wontfix => "wontfix",
        }
    }

    /// Closed tickets no longer block anything.
    pub fn is_closed(self) -> bool {
        matches!(self, Status::Resolved | Status::Wontfix)
    }

    /// A claimed ticket holds its `touches` until it is closed.
    pub fn holds_claim(self) -> bool {
        matches!(self, Status::Claimed | Status::NeedsInfo)
    }
}

impl FromStr for Status {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Status::ALL
            .into_iter()
            .find(|status| status.as_str() == s)
            .ok_or_else(|| s.to_string())
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.as_str())
    }
}

/// `Display` for enums whose file spelling is fixed by the templates.
macro_rules! spelled {
    ($ty:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        impl $ty {
            pub fn as_str(self) -> &'static str {
                match self { $($ty::$variant => $text),+ }
            }
        }
        impl fmt::Display for $ty {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.pad(self.as_str())
            }
        }
    };
}

spelled!(Route { Floor => "floor", Upstairs => "upstairs" });
spelled!(Tier { Worker => "worker", WorkerStrong => "worker-strong" });
spelled!(Mode { Normal => "normal", Yolo => "yolo" });
spelled!(Pressure { Low => "low", Normal => "normal", High => "high", Max => "max" });
spelled!(Verdict { Pending => "pending", Accepted => "accepted", Rework => "rework" });
spelled!(InboxKind { Clarify => "clarify", Escalate => "escalate" });
spelled!(InboxStatus { Open => "open", Answered => "answered", Forwarded => "forwarded" });

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Route {
    Floor,
    Upstairs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tier {
    #[default]
    Worker,
    WorkerStrong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Normal,
    Yolo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pressure {
    Low,
    Normal,
    High,
    Max,
}

impl Pressure {
    pub const ALL: [Pressure; 4] = [
        Pressure::Low,
        Pressure::Normal,
        Pressure::High,
        Pressure::Max,
    ];
}

impl FromStr for Pressure {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Pressure::ALL
            .into_iter()
            .find(|p| p.as_str() == s)
            .ok_or_else(|| format!("`{s}`: pressure is low, normal, high or max"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    #[default]
    Pending,
    Accepted,
    Rework,
}

/// `spec.md` frontmatter.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SpecMeta {
    pub protocol: u32,
    pub feature: String,
    #[serde(default)]
    pub mode: Mode,
    pub pressure: Option<Pressure>,
    pub verification: String,
    #[serde(default)]
    pub verdict: Verdict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Budget {
    pub runs: Option<u32>,
}

/// Ticket frontmatter. Status and blocking live in the body's lines.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct TicketMeta {
    pub protocol: u32,
    pub route: Route,
    #[serde(default)]
    pub tier: Tier,
    pub verify: String,
    pub touches: Vec<String>,
    pub budget: Option<Budget>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Claimer {
    Ops,
    Implementer,
}

/// Report frontmatter.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ReportMeta {
    pub protocol: u32,
    pub ticket: String,
    pub round: u32,
    pub by: Claimer,
    pub commit: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InboxKind {
    Clarify,
    Escalate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InboxStatus {
    #[default]
    Open,
    Answered,
    Forwarded,
}

/// Inbox item frontmatter.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct InboxMeta {
    pub protocol: u32,
    pub ticket: String,
    pub kind: InboxKind,
    pub suggested_tier: u8,
    #[serde(default)]
    pub status: InboxStatus,
}
