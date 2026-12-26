//! What the agents read and write.
//!
//! These are stand-ins until the claim record (#3) lands in `crates/core`.
//! They follow the fields proposed there.

use serde::{Deserialize, Serialize};
use tekmerion_core::Notice;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub id: String,
    pub title: String,
    pub retracted: bool,
    /// What Crossref said about it. `retracted` alone can't say "not checked".
    #[serde(default)]
    pub notice: Notice,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub doi: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    /// Why no claim came out of it, such as a page that would not open.
    #[serde(default)]
    pub problem: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Claim {
    pub id: String,
    pub text: String,
    /// Copied exactly from the source.
    pub quote: String,
    pub source_id: String,
    /// Set by the Skeptic.
    #[serde(default)]
    pub review: Option<Review>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Supported,
    NotSupported,
    Unclear,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Review {
    pub verdict: Verdict,
    /// Source that said it first. `None` means origin unknown.
    pub origin: Option<String>,
    /// Claims in the record that disagree with this one.
    pub disputed_by: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkedBy {
    #[default]
    Agent,
    User,
}

/// One key line of the report.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub id: String,
    pub text: String,
    /// Claims that back it.
    pub claims: Vec<String>,
    /// Other lines it rests on.
    #[serde(default)]
    pub rests_on: Vec<String>,
    #[serde(default)]
    pub linked_by: LinkedBy,
    /// No claim backs this line any more. The user can drop it.
    #[serde(default)]
    pub unbacked: bool,
    /// Something it rested on was taken out, so the user should look at it.
    #[serde(default)]
    pub check_again: bool,
    /// The user took it out. It stays in the run, so lines under it keep their link.
    #[serde(default)]
    pub dropped: bool,
}
