//! The claim record: which line rests on which claim, and which source each
//! claim came from. No network and no database.
//!
//! One shape serves both ways in: a draft the user pasted, and a report we
//! wrote. `example-report.json` shows it in full.

mod judge;

use serde::{Deserialize, Serialize};

pub use judge::{Reason, Standing, State};

const MAX_TITLE: usize = 500;
const MAX_TEXT: usize = 5_000;
const MAX_URL: usize = 2_000;
const MAX_AUTHOR: usize = 200;
const MAX_DATE: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// The user's own text.
    Draft,
    /// A report written from a question.
    Question,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub id: String,
    pub kind: Kind,
    /// The question, or a name for the draft.
    pub title: String,
    pub created_at: String,
    /// Set when this was opened from a saved run, with the time it was saved.
    /// Always show it, so nobody takes it for a live run.
    #[serde(default)]
    pub saved_run: Option<String>,
    pub sources: Vec<Source>,
    pub claims: Vec<Claim>,
    /// In reading order.
    pub lines: Vec<Line>,
}

/// What the publisher has said about a paper since it came out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Notice {
    #[default]
    NotChecked,
    /// The DOI is not in Crossref. That does not make the paper fake.
    NotFound,
    /// Checked, and no notice found.
    NoneFound,
    Corrected,
    Concern,
    Retracted,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub id: String,
    pub title: String,
    pub authors: Vec<String>,
    pub year: Option<i32>,
    /// Without `https://doi.org/`, in lower case.
    pub doi: Option<String>,
    pub url: Option<String>,
    pub notice: Notice,
    /// When the publisher posted the notice.
    pub notice_date: Option<String>,
    /// Sources this one already counts, so the two are not independent.
    pub includes: Vec<String>,
    /// Crossed out by the user.
    pub crossed_out: bool,
}

/// One thing one source says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Claim {
    pub id: String,
    pub source_id: String,
    pub text: String,
    /// Copied exactly from the source. Empty when none was found.
    pub quote: String,
    pub found_at: String,
    /// `None` means nobody has checked it yet.
    pub review: Option<Review>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Supported,
    NotSupported,
    Unclear,
    /// We could not open the paper, so there was nothing to check.
    CouldNotOpen,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub verdict: Verdict,
    /// Source that said it first. `None` means origin unknown.
    #[serde(default)]
    pub origin: Option<String>,
    /// Claims in this report that say the opposite.
    #[serde(default)]
    pub disputed_by: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkedBy {
    Agent,
    User,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub id: String,
    pub text: String,
    /// Claims that back it.
    pub claims: Vec<String>,
    /// Earlier lines it would fall without.
    pub rests_on: Vec<String>,
    pub linked_by: LinkedBy,
    /// A new wording to offer. `text` never changes by itself.
    pub suggestion: Option<Suggestion>,
    /// The user took this line out. It can be put back.
    #[serde(default)]
    pub dropped: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Suggestion {
    pub text: String,
    pub claims: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewSource {
    pub title: String,
    #[serde(default)]
    pub authors: Vec<String>,
    pub year: Option<i32>,
    pub doi: Option<String>,
    pub url: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewClaim {
    pub source_id: String,
    pub text: String,
    #[serde(default)]
    pub quote: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewLine {
    pub text: String,
    #[serde(default)]
    pub claims: Vec<String>,
    #[serde(default)]
    pub rests_on: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Links {
    pub claims: Vec<String>,
    pub rests_on: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// The thing to change is not in this report.
    NotFound(String),
    /// The change breaks a rule of the record.
    Invalid(String),
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Problem::NotFound(id) => write!(f, "there is no {id}"),
            Problem::Invalid(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for Problem {}

fn invalid<T>(why: impl Into<String>) -> Result<T, Problem> {
    Err(Problem::Invalid(why.into()))
}

impl Report {
    pub fn new(id: String, kind: Kind, title: &str, now: &str) -> Result<Self, Problem> {
        Ok(Self {
            id,
            kind,
            title: text("title", title, MAX_TITLE)?,
            created_at: now.to_string(),
            saved_run: None,
            sources: Vec::new(),
            claims: Vec::new(),
            lines: Vec::new(),
        })
    }

    /// Builds a report from a file again, one item at a time, so a file that
    /// breaks a rule is refused.
    pub fn rebuild(id: String, from: &Report, saved_at: &str) -> Result<Self, Problem> {
        let mut new = Self::new(id, from.kind, &from.title, &from.created_at)?;
        new.saved_run = Some(saved_at.to_string());
        for s in &from.sources {
            let made = new.add_source(NewSource {
                title: s.title.clone(),
                authors: s.authors.clone(),
                year: s.year,
                doi: s.doi.clone(),
                url: s.url.clone(),
            })?;
            new.set_notice(&made.id, s.notice, s.notice_date.clone())?;
            new.cross_out(&made.id, s.crossed_out)?;
        }
        for s in &from.sources {
            new.set_includes(&s.id, s.includes.clone())?;
        }
        for c in &from.claims {
            let claim = NewClaim {
                source_id: c.source_id.clone(),
                text: c.text.clone(),
                quote: c.quote.clone(),
            };
            new.add_claim(claim, &c.found_at)?;
        }
        for c in &from.claims {
            if let Some(review) = &c.review {
                new.set_review(&c.id, review.clone())?;
            }
        }
        for l in &from.lines {
            let line = NewLine {
                text: l.text.clone(),
                claims: l.claims.clone(),
                rests_on: l.rests_on.clone(),
            };
            let made = new.add_line(line, l.linked_by)?;
            new.suggest(&made.id, l.suggestion.clone())?;
            new.drop_line(&made.id, l.dropped)?;
        }
        // Anything the rules would have written differently was not ours.
        if (&new.sources, &new.claims, &new.lines) != (&from.sources, &from.claims, &from.lines) {
            return invalid("this file was changed after it was saved");
        }
        Ok(new)
    }

    pub fn add_source(&mut self, new: NewSource) -> Result<Source, Problem> {
        let doi = new.doi.as_deref().map(tidy_doi).transpose()?;
        if let Some(same) = self.sources.iter().find(|s| doi.is_some() && s.doi == doi) {
            return invalid(format!("{} already has this DOI", same.id));
        }
        // These end up as links on a page, so nothing like `javascript:`.
        if let Some(url) = &new.url {
            let rest = url
                .strip_prefix("https://")
                .or_else(|| url.strip_prefix("http://"));
            if rest.is_none_or(|r| r.is_empty() || r.contains(char::is_whitespace)) {
                return invalid("a url must start with https:// or http://, and have no spaces");
            }
            text("url", url, MAX_URL)?;
        }
        for author in &new.authors {
            text("an author", author, MAX_AUTHOR)?;
        }
        if new.year.is_some_and(|y| !(1000..=2100).contains(&y)) {
            return invalid("the year must be between 1000 and 2100");
        }
        let source = Source {
            id: next_id("s", self.sources.iter().map(|s| &s.id)),
            title: text("title", &new.title, MAX_TITLE)?,
            authors: new.authors,
            year: new.year,
            doi,
            url: new.url,
            notice: Notice::NotChecked,
            notice_date: None,
            includes: Vec::new(),
            crossed_out: false,
        };
        self.sources.push(source.clone());
        Ok(source)
    }

    /// Saves what a retraction check found.
    pub fn set_notice(
        &mut self,
        source_id: &str,
        notice: Notice,
        date: Option<String>,
    ) -> Result<Source, Problem> {
        if let Some(date) = &date {
            text("date", date, MAX_DATE)?;
        }
        let source = find(&mut self.sources, source_id, |s| &s.id)?;
        source.notice = notice;
        source.notice_date = date;
        Ok(source.clone())
    }

    pub fn set_includes(
        &mut self,
        source_id: &str,
        includes: Vec<String>,
    ) -> Result<Source, Problem> {
        if includes.iter().any(|id| id == source_id) {
            return invalid("a source cannot include itself");
        }
        known("source", &includes, self.sources.iter().map(|s| &s.id))?;
        let source = find(&mut self.sources, source_id, |s| &s.id)?;
        source.includes = includes;
        Ok(source.clone())
    }

    pub fn cross_out(&mut self, source_id: &str, crossed_out: bool) -> Result<Source, Problem> {
        let source = find(&mut self.sources, source_id, |s| &s.id)?;
        source.crossed_out = crossed_out;
        Ok(source.clone())
    }

    pub fn add_claim(&mut self, new: NewClaim, now: &str) -> Result<Claim, Problem> {
        known(
            "source",
            std::slice::from_ref(&new.source_id),
            self.sources.iter().map(|s| &s.id),
        )?;
        if new.quote.chars().count() > MAX_TEXT {
            return invalid(format!("a quote can have at most {MAX_TEXT} characters"));
        }
        let claim = Claim {
            id: next_id("c", self.claims.iter().map(|c| &c.id)),
            source_id: new.source_id,
            text: text("text", &new.text, MAX_TEXT)?,
            quote: new.quote,
            found_at: now.to_string(),
            review: None,
        };
        self.claims.push(claim.clone());
        Ok(claim)
    }

    pub fn set_review(&mut self, claim_id: &str, review: Review) -> Result<Claim, Problem> {
        known(
            "source",
            review.origin.as_slice(),
            self.sources.iter().map(|s| &s.id),
        )?;
        known(
            "claim",
            &review.disputed_by,
            self.claims.iter().map(|c| &c.id),
        )?;
        if review.disputed_by.iter().any(|id| id == claim_id) {
            return invalid("a claim cannot dispute itself");
        }
        let claim = find(&mut self.claims, claim_id, |c| &c.id)?;
        if review.verdict == Verdict::Supported && claim.quote.trim().is_empty() {
            return invalid("a claim with no quote cannot be marked supported");
        }
        claim.review = Some(review);
        Ok(claim.clone())
    }

    pub fn add_line(&mut self, new: NewLine, linked_by: LinkedBy) -> Result<Line, Problem> {
        self.check_links(self.lines.len(), &new.claims, &new.rests_on)?;
        let line = Line {
            id: next_id("l", self.lines.iter().map(|l| &l.id)),
            text: text("text", &new.text, MAX_TEXT)?,
            claims: new.claims,
            rests_on: new.rests_on,
            linked_by,
            suggestion: None,
            dropped: false,
        };
        self.lines.push(line.clone());
        Ok(line)
    }

    /// Changes what a line rests on. A link the user made is not overwritten by
    /// an agent.
    pub fn set_links(
        &mut self,
        line_id: &str,
        links: Links,
        linked_by: LinkedBy,
    ) -> Result<Line, Problem> {
        let at = self
            .lines
            .iter()
            .position(|l| l.id == line_id)
            .ok_or_else(|| Problem::NotFound(line_id.to_string()))?;
        self.check_links(at, &links.claims, &links.rests_on)?;
        let line = &mut self.lines[at];
        if line.linked_by == LinkedBy::User && linked_by == LinkedBy::Agent {
            return invalid(format!("the user set the links of {line_id}"));
        }
        line.claims = links.claims;
        line.rests_on = links.rests_on;
        line.linked_by = linked_by;
        Ok(line.clone())
    }

    pub fn suggest(
        &mut self,
        line_id: &str,
        suggestion: Option<Suggestion>,
    ) -> Result<Line, Problem> {
        if let Some(new) = &suggestion {
            text("text", &new.text, MAX_TEXT)?;
            if new.claims.is_empty() {
                return invalid("a suggestion needs at least one claim");
            }
            known("claim", &new.claims, self.claims.iter().map(|c| &c.id))?;
        }
        let line = find(&mut self.lines, line_id, |l| &l.id)?;
        line.suggestion = suggestion;
        Ok(line.clone())
    }

    pub fn drop_line(&mut self, line_id: &str, dropped: bool) -> Result<Line, Problem> {
        let line = find(&mut self.lines, line_id, |l| &l.id)?;
        line.dropped = dropped;
        Ok(line.clone())
    }

    /// A line rests only on earlier ones, so links never go in a circle.
    fn check_links(
        &self,
        at: usize,
        claims: &[String],
        rests_on: &[String],
    ) -> Result<(), Problem> {
        known("claim", claims, self.claims.iter().map(|c| &c.id))?;
        known(
            "earlier line",
            rests_on,
            self.lines[..at].iter().map(|l| &l.id),
        )
    }
}

fn find<'a, T>(
    items: &'a mut [T],
    id: &str,
    id_of: impl Fn(&T) -> &String,
) -> Result<&'a mut T, Problem> {
    items
        .iter_mut()
        .find(|item| id_of(item) == id)
        .ok_or_else(|| Problem::NotFound(id.to_string()))
}

/// Every id must exist, and appear once.
fn known<'a>(
    what: &str,
    ids: &[String],
    all: impl Iterator<Item = &'a String> + Clone,
) -> Result<(), Problem> {
    for (n, id) in ids.iter().enumerate() {
        if !all.clone().any(|other| other == id) {
            return invalid(format!("there is no {what} {id}"));
        }
        if ids[..n].contains(id) {
            return invalid(format!("{id} is listed twice"));
        }
    }
    Ok(())
}

fn next_id<'a>(prefix: &str, ids: impl Iterator<Item = &'a String>) -> String {
    let last = ids
        .filter_map(|id| id.strip_prefix(prefix)?.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    format!("{prefix}{}", last + 1)
}

fn text(name: &str, value: &str, max: usize) -> Result<String, Problem> {
    let value = value.trim();
    if value.is_empty() {
        return invalid(format!("{name} is empty"));
    }
    if value.chars().count() > max {
        return invalid(format!("{name} can have at most {max} characters"));
    }
    Ok(value.to_string())
}

/// DOIs are not case sensitive, so one spelling is kept.
fn tidy_doi(doi: &str) -> Result<String, Problem> {
    let doi = doi.trim().to_lowercase();
    let bare = [
        "https://doi.org/",
        "http://doi.org/",
        "https://dx.doi.org/",
        "http://dx.doi.org/",
        "doi:",
    ]
    .iter()
    .find_map(|start| doi.strip_prefix(start))
    .unwrap_or(&doi)
    .trim();
    let whole = bare
        .strip_prefix("10.")
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(who, what)| !who.is_empty() && !what.is_empty());
    if !whole || bare.len() > MAX_URL || bare.contains(char::is_whitespace) {
        return invalid(format!("{doi} is not a DOI"));
    }
    Ok(bare.to_string())
}
