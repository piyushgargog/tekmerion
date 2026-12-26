//! Puts the agents behind the loop's steps.

use std::future::Future;
use std::sync::Arc;

use crate::record::{Claim, Source};
use crate::run::{Run, Stage, Steps};
use crate::{Error, Models, Tier, Transport, link, review, usable, write};

/// Discovery and the Extractor, which live in `crates/search` (#10, #12).
pub trait Search: Send + Sync {
    fn find(
        &self,
        targets: &[String],
    ) -> impl Future<Output = Result<(Vec<Source>, Vec<Claim>), Error>> + Send;
}

pub struct Team<T: Transport, S> {
    /// Shared with the search step, so limits are counted in one place.
    pub models: Arc<Models<T>>,
    pub search: S,
    /// Flash has only 20 free requests a day, so use Lite while building.
    pub writer: Tier,
}

impl<T: Transport, S: Search> Steps for Team<T, S> {
    async fn step(&self, stage: Stage, run: &mut Run) -> Result<(), Error> {
        match stage {
            Stage::Search => {
                let (sources, claims) = self.search.find(&run.targets).await?;
                // A source seen before is replaced, so a new retraction shows.
                for source in sources {
                    match run.sources.iter_mut().find(|s| s.id == source.id) {
                        Some(old) => *old = source,
                        None => run.sources.push(source),
                    }
                }
                let before = run.claims.len();
                for claim in claims {
                    if !run.claims.iter().any(|c| c.id == claim.id) {
                        run.claims.push(claim);
                    }
                }
                // A line with no usable claim left, say because its only source is
                // now known to be retracted, is repaired along with the rest. One
                // with another source left stands as it is.
                let usable_ids: Vec<&str> = usable(&run.claims, &run.sources, &run.crossed_out)
                    .iter()
                    .map(|c| c.id.as_str())
                    .collect();
                for line in &run.lines {
                    // A claim still waiting for its check is not lost yet.
                    let lost = !line.claims.is_empty()
                        && line.claims.iter().all(|id| {
                            !usable_ids.contains(&id.as_str())
                                && run.claims.iter().any(|c| &c.id == id && c.review.is_some())
                        });
                    if lost && !line.dropped && !run.repair.contains(&line.id) {
                        run.repair.push(line.id.clone());
                    }
                }
                // A claim already saved may be enough to repair a line.
                if run.claims.len() == before
                    && usable(&run.claims, &run.sources, &run.crossed_out).is_empty()
                {
                    return Err(Error::BadReply("no claim left to write from".into()));
                }
            }
            Stage::Check => review(&self.models, &mut run.claims).await?,
            Stage::Write => {
                run.lines = write(
                    &self.models,
                    self.writer,
                    &run.question,
                    &run.claims,
                    &run.sources,
                    &run.crossed_out,
                    &run.lines,
                    &run.repair,
                )
                .await?;
            }
            Stage::Link => link(&self.models, &mut run.lines).await?,
        }
        Ok(())
    }
}
