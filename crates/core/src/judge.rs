//! What happens to each line when a source is crossed out. Plain code, no AI.

use serde::{Deserialize, Serialize};

use crate::{Claim, Line, Notice, Report, Source, Verdict};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// At least one independent source is left. It does not mean the line is true.
    Stands,
    Falls,
    /// Something under it changed, so the user should look at it.
    CheckAgain,
    /// Nothing was ever cited for it.
    NoSource,
    /// The user took the line out.
    Dropped,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// Every source it had is crossed out.
    SourcesGone,
    /// None of its sources say this.
    NotSupported,
    /// All that is left has been retracted.
    LeftRetracted,
    /// All that is left repeats or counts a source that is gone, or is retracted.
    LeftNotIndependent,
    /// It rests on lines that fell, were dropped, need a check or cite nothing.
    LineChanged,
}

/// Where one line stands now. Worked out each time, never saved.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Standing {
    pub line: String,
    pub state: State,
    pub reason: Option<Reason>,
    /// Its sources that still back it, even weakly.
    pub left: Vec<String>,
    /// Its sources that are crossed out.
    pub gone: Vec<String>,
    /// The lines it rests on that are in trouble.
    pub because: Vec<String>,
    /// The saved suggestion can be offered: the line needs one, and every
    /// claim in it still holds.
    pub offer_suggestion: bool,
}

#[derive(PartialEq)]
enum Backing {
    None,
    Retracted,
    NotIndependent,
    Good,
}

impl Report {
    /// One answer per line, in the same order.
    pub fn judge(&self) -> Vec<Standing> {
        let mut done: Vec<Standing> = Vec::with_capacity(self.lines.len());
        for line in &self.lines {
            // A line rests only on earlier ones, so theirs are ready.
            let standing = self.judge_line(line, &done);
            done.push(standing);
        }
        done
    }

    fn judge_line(&self, line: &Line, earlier: &[Standing]) -> Standing {
        let claims: Vec<&Claim> = line.claims.iter().filter_map(|id| self.claim(id)).collect();
        let backing: Vec<Backing> = claims.iter().map(|c| self.backing(c)).collect();

        let (mut left, mut gone) = (Vec::new(), Vec::new());
        for (claim, backing) in claims.iter().zip(&backing) {
            let list = if self.crossed_out(&claim.source_id) {
                &mut gone
            } else if *backing != Backing::None {
                &mut left
            } else {
                continue;
            };
            if !list.contains(&claim.source_id) {
                list.push(claim.source_id.clone());
            }
        }
        let because: Vec<String> = earlier
            .iter()
            .filter(|s| line.rests_on.contains(&s.line) && s.state != State::Stands)
            .map(|s| s.line.clone())
            .collect();

        let (state, reason) = if line.dropped {
            (State::Dropped, None)
        } else if claims.is_empty() && line.rests_on.is_empty() {
            (State::NoSource, None)
        } else if !claims.is_empty() && left.is_empty() {
            let reason = if gone.is_empty() {
                Reason::NotSupported
            } else {
                Reason::SourcesGone
            };
            (State::Falls, Some(reason))
        } else if !claims.is_empty() && !backing.contains(&Backing::Good) {
            let reason = if backing.contains(&Backing::NotIndependent) {
                Reason::LeftNotIndependent
            } else {
                Reason::LeftRetracted
            };
            (State::CheckAgain, Some(reason))
        } else if !because.is_empty() {
            (State::CheckAgain, Some(Reason::LineChanged))
        } else {
            (State::Stands, None)
        };

        let offer_suggestion = matches!(state, State::Falls | State::CheckAgain)
            && line.suggestion.as_ref().is_some_and(|new| {
                new.claims
                    .iter()
                    .all(|id| self.claim(id).map(|c| self.backing(c)) == Some(Backing::Good))
            });
        Standing {
            line: line.id.clone(),
            state,
            reason,
            left,
            gone,
            because,
            offer_suggestion,
        }
    }

    /// How well one claim still backs a line.
    fn backing(&self, claim: &Claim) -> Backing {
        let review = claim.review.as_ref();
        if self.crossed_out(&claim.source_id)
            || review.is_some_and(|r| r.verdict == Verdict::NotSupported)
        {
            return Backing::None;
        }
        if self.retracted(&claim.source_id) {
            return Backing::Retracted;
        }
        let first = review.and_then(|r| r.origin.as_deref());
        let repeats = first.is_some_and(|id| self.crossed_out(id) || self.retracted(id));
        if repeats || self.counts_a_crossed_out(&claim.source_id) {
            return Backing::NotIndependent;
        }
        Backing::Good
    }

    /// Whether this source counted a crossed-out one, directly or through another.
    fn counts_a_crossed_out(&self, id: &str) -> bool {
        let mut seen = vec![id];
        let mut at = 0;
        while at < seen.len() {
            for inside in self.source(seen[at]).iter().flat_map(|s| &s.includes) {
                if self.crossed_out(inside) {
                    return true;
                }
                if !seen.contains(&inside.as_str()) {
                    seen.push(inside);
                }
            }
            at += 1;
        }
        false
    }

    fn claim(&self, id: &str) -> Option<&Claim> {
        self.claims.iter().find(|c| c.id == id)
    }

    fn source(&self, id: &str) -> Option<&Source> {
        self.sources.iter().find(|s| s.id == id)
    }

    fn crossed_out(&self, id: &str) -> bool {
        self.source(id).is_some_and(|s| s.crossed_out)
    }

    fn retracted(&self, id: &str) -> bool {
        self.source(id)
            .is_some_and(|s| s.notice == Notice::Retracted)
    }
}
