//! Our own agent loop. The run is saved after every step, so a stopped run
//! carries on from where it was.

use std::future::Future;

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::record::{Claim, Line, Source};
use crate::store::Store;

/// A step that fails this many times in a row goes to the user.
const MAX_TRIES: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Search,
    Check,
    Write,
    Link,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    AwaitingApproval,
    Working(Stage),
    AskUser { stage: Stage, problem: String },
    Done,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub id: String,
    pub question: String,
    pub plan: Vec<String>,
    pub state: State,
    /// What to search for now.
    pub targets: Vec<String>,
    /// Lines being repaired. Empty on the first pass.
    pub repair: Vec<String>,
    /// Sources the user crossed out. Their claims must not be cited again.
    #[serde(default)]
    pub crossed_out: Vec<String>,
    pub tries: u32,
    pub sources: Vec<Source>,
    pub claims: Vec<Claim>,
    pub lines: Vec<Line>,
}

/// The work done at each stage.
pub trait Steps {
    /// Change `run` for this stage. An `Err` counts as one failed try.
    fn step(&self, stage: Stage, run: &mut Run) -> impl Future<Output = Result<(), Error>> + Send;
}

impl Run {
    pub fn new(id: impl Into<String>, question: impl Into<String>, plan: Vec<String>) -> Self {
        Self {
            id: id.into(),
            question: question.into(),
            plan,
            state: State::AwaitingApproval,
            targets: Vec::new(),
            repair: Vec::new(),
            crossed_out: Vec::new(),
            tries: 0,
            sources: Vec::new(),
            claims: Vec::new(),
            lines: Vec::new(),
        }
    }

    /// The user accepts the plan, possibly after editing it.
    pub fn approve(&mut self, plan: Vec<String>) -> bool {
        if self.state != State::AwaitingApproval || plan.is_empty() {
            return false;
        }
        self.targets = plan.clone();
        self.plan = plan;
        self.state = State::Working(Stage::Search);
        true
    }

    /// The user crosses out a source, and the cross-out rule (#4) says which
    /// lines fell. Only those lines go back to search.
    pub fn cross_out(&mut self, source: &str, fallen: &[String]) -> bool {
        let known = self.sources.iter().any(|s| s.id == source)
            || self.claims.iter().any(|c| c.source_id == source);
        if self.state != State::Done || !known {
            return false;
        }
        if !self.crossed_out.iter().any(|s| s == source) {
            self.crossed_out.push(source.to_string());
        }
        let lines: Vec<&Line> = self
            .lines
            .iter()
            .filter(|l| fallen.contains(&l.id))
            .collect();
        if !lines.is_empty() {
            self.targets = lines.iter().map(|l| l.text.clone()).collect();
            self.repair = lines.iter().map(|l| l.id.clone()).collect();
            self.tries = 0;
            self.state = State::Working(Stage::Search);
        }
        true
    }

    /// The user says to try the failed step again.
    pub fn retry(&mut self) -> bool {
        let State::AskUser { stage, .. } = self.state else {
            return false;
        };
        self.tries = 0;
        self.state = State::Working(stage);
        true
    }
}

/// Works until the run is done or needs the user.
///
/// A [`Error::LimitReached`] stops the loop without counting a failure, so the
/// run can carry on later. Reviews finished before a failure are saved.
pub async fn advance(run: &mut Run, steps: &impl Steps, store: &Store) -> Result<(), Error> {
    store.save(run)?;
    while let State::Working(stage) = run.state {
        // Work on a copy, so a half-done step leaves no trace.
        let mut next = run.clone();
        match steps.step(stage, &mut next).await {
            Ok(()) => {
                *run = next;
                run.tries = 0;
                run.state = match stage {
                    Stage::Search => State::Working(Stage::Check),
                    Stage::Check => State::Working(Stage::Write),
                    Stage::Write => State::Working(Stage::Link),
                    Stage::Link => {
                        run.repair.clear();
                        State::Done
                    }
                };
            }
            Err(error) => {
                // Each review stands on its own and cost a request, so keep them.
                if stage == Stage::Check {
                    run.claims = next.claims;
                }
                if matches!(error, Error::LimitReached(_) | Error::MissingKey(_)) {
                    store.save(run)?;
                    return Err(error);
                }
                run.tries += 1;
                if run.tries >= MAX_TRIES {
                    run.state = State::AskUser {
                        stage,
                        problem: error.to_string(),
                    };
                }
            }
        }
        store.save(run)?;
    }
    Ok(())
}
