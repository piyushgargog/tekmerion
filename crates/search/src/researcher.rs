//! Discovery, the retraction check and the Extractor, behind the agents' search step.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use agents::{Claim, Error, Models, Search, Source, Transport};
use tekmerion_core::Notice;

use crate::discovery::Discovery;
use crate::extract::extract;
use crate::http::Fetch;
use crate::paper::Paper;
use crate::retraction::{Crossref, Status, Why};
use crate::text;

/// Flash Lite has 500 free requests a day, and each paper takes one.
const PAPERS_PER_TARGET: usize = 4;

pub struct Researcher<H, T: Transport> {
    http: H,
    models: Arc<Models<T>>,
    discovery: Discovery,
    crossref: Crossref,
    statuses: Mutex<HashMap<String, Status>>,
    reasons: Mutex<HashMap<String, String>>,
}

impl<H: Fetch, T: Transport> Researcher<H, T> {
    pub fn new(http: H, models: Arc<Models<T>>, discovery: Discovery) -> Self {
        Self {
            http,
            models,
            discovery,
            crossref: Crossref::default(),
            statuses: Mutex::default(),
            reasons: Mutex::default(),
        }
    }

    /// Asks Crossref about one DOI, in turn with the searches, so together they
    /// stay under its limit.
    pub async fn check(&self, doi: &str) -> Notice {
        notice(self.crossref.check(&self.http, Some(doi)).await)
    }

    /// What Crossref said about a source. `Source` only holds "retracted or not",
    /// so the screen needs this to show "not checked".
    pub fn status(&self, source_id: &str) -> Option<Status> {
        self.statuses.lock().unwrap().get(source_id).copied()
    }

    /// Why a source ended up with no claims, keeping "couldn't open" and
    /// "opened, no claims found" distinct.
    pub fn reason(&self, source_id: &str) -> Option<String> {
        self.reasons.lock().unwrap().get(source_id).cloned()
    }

    async fn claims(&self, paper: &Paper, id: &str) -> Result<Vec<Claim>, Error> {
        // From an earlier search, when it may not have opened.
        self.reasons.lock().unwrap().remove(id);
        let mut last_err = None;
        for url in paper.pdf.iter().chain([&paper.link]) {
            match text::read(&self.http, url).await {
                Ok(text) => {
                    let found = extract(&self.models, id, &text).await?;
                    if found.is_empty() {
                        self.reasons
                            .lock()
                            .unwrap()
                            .insert(id.to_string(), "opened, no claims found".to_string());
                    }
                    return Ok(found);
                }
                Err(e) => last_err = Some(e),
            }
        }
        if let Some(err) = last_err {
            self.reasons
                .lock()
                .unwrap()
                .insert(id.to_string(), format!("couldn't open: {err}"));
        }
        Ok(Vec::new())
    }
}

impl<H: Fetch, T: Transport> Search for Researcher<H, T> {
    async fn find(&self, targets: &[String]) -> Result<(Vec<Source>, Vec<Claim>), Error> {
        let (mut sources, mut claims) = (Vec::<Source>::new(), Vec::new());
        let mut failed = None;
        for target in targets {
            let papers = match self
                .discovery
                .find(&self.http, target, PAPERS_PER_TARGET)
                .await
            {
                Ok(papers) => papers,
                Err(message) => {
                    failed = Some(Error::Api(message));
                    continue;
                }
            };
            for paper in papers {
                let id = paper
                    .doi
                    .clone()
                    .or_else(|| paper.arxiv_id.as_ref().map(|a| format!("arxiv:{a}")))
                    .unwrap_or_else(|| paper.link.clone());
                if sources.iter().any(|s| s.id == id) {
                    continue;
                }
                // Checked before anything from the paper is used.
                let status = self.crossref.check(&self.http, paper.doi.as_deref()).await;
                self.statuses.lock().unwrap().insert(id.clone(), status);
                let retracted = status == Status::Retracted;
                if status == Status::Notice {
                    continue;
                }
                let mut problem = None;
                if !retracted {
                    match self.claims(&paper, &id).await {
                        Ok(found) => {
                            claims.extend(found);
                            problem = self.reason(&id);
                        }
                        // One bad answer does not sink the other papers.
                        Err(e @ (Error::BadReply(_) | Error::Api(_))) => {
                            problem = Some("opened, but the AI could not read it".to_string());
                            failed = Some(e);
                        }
                        Err(e) => return Err(e),
                    }
                }
                sources.push(Source {
                    id,
                    title: paper.title,
                    retracted,
                    notice: notice(status),
                    authors: paper.authors,
                    year: paper.year.map(i32::from),
                    doi: paper.doi,
                    url: Some(paper.link),
                    problem,
                });
            }
        }
        match failed {
            Some(error) if sources.iter().all(|s| s.problem.is_some()) => Err(error),
            _ => Ok((sources, claims)),
        }
    }
}

/// The same answer in the words of the claim record.
fn notice(status: Status) -> Notice {
    match status {
        Status::Retracted => Notice::Retracted,
        Status::Concern => Notice::Concern,
        Status::Corrected => Notice::Corrected,
        Status::Clear => Notice::NoneFound,
        Status::NotChecked(Why::NotInCrossref) => Notice::NotFound,
        Status::Notice | Status::NotChecked(_) => Notice::NotChecked,
    }
}
