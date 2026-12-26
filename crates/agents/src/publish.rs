//! Puts the agents' work into the team's claim record (`crates/core`, saved by
//! `crates/server`). There a line's text never changes, so a repair is only
//! ever saved as a suggestion.

use std::collections::HashMap;

use server::{Store as Record, Who};
use tekmerion_core as core;

use crate::record::{Claim, Line, LinkedBy, Source, Verdict};
use crate::run::{Run, State};
use crate::writer::MAX_TEXT;
use crate::{Error, Models, Tier, Transport, usable, write};

// The most the record takes.
const MAX_TITLE: usize = 500;

/// Saves a finished run as a new report and returns its id. The record gives
/// sources, claims and lines its own ids.
pub fn publish(run: &Run, record: &Record) -> Result<String, Error> {
    if run.state != State::Done {
        return Err(Error::Store("only a finished run can be published".into()));
    }
    // A run the record would refuse must not leave half a report behind.
    copy(run, &Record::in_memory().map_err(failed)?)?;
    copy(run, record)
}

fn copy(run: &Run, record: &Record) -> Result<String, Error> {
    let report = record
        .create(core::Kind::Question, &cut(&run.question), Who::User)
        .map_err(failed)?
        .id;

    let mut sources = HashMap::new();
    for source in &run.sources {
        let new = core::NewSource {
            title: match cut(&source.title) {
                blank if blank.is_empty() => "Untitled".into(),
                title => title,
            },
            ..core::NewSource::default()
        };
        let id = record
            .add_source(&report, new, Who::Agent("Discovery"))
            .map_err(failed)?
            .id;
        // "Not retracted" here does not mean anyone checked, so only a
        // retraction is saved.
        if source.retracted {
            record
                .set_notice(
                    &report,
                    &id,
                    core::Notice::Retracted,
                    None,
                    Who::Agent("Discovery"),
                )
                .map_err(failed)?;
        }
        sources.insert(source.id.as_str(), id);
    }
    for old in &run.crossed_out {
        record
            .cross_out(&report, &new_id(&sources, old)?, true, Who::User)
            .map_err(failed)?;
    }

    let mut claims = HashMap::new();
    // A claim that is blank or too long for the record is left out, unless a line
    // cites it. Then the record refuses the run, because the line would lose its proof.
    let kept: Vec<_> = run
        .claims
        .iter()
        .filter(|c| {
            let fits = !c.text.trim().is_empty()
                && c.text.chars().count() <= MAX_TEXT
                && c.quote.chars().count() <= MAX_TEXT;
            fits || run.lines.iter().any(|l| l.claims.contains(&c.id))
        })
        .collect();
    for claim in &kept {
        let new = core::NewClaim {
            source_id: new_id(&sources, &claim.source_id)?,
            text: claim.text.clone(),
            quote: claim.quote.clone(),
        };
        let id = record
            .add_claim(&report, new, Who::Agent("Extractor"))
            .map_err(failed)?
            .id;
        claims.insert(claim.id.as_str(), id);
    }
    // After all the claims, because one review can name another claim.
    for claim in &kept {
        let Some(review) = &claim.review else {
            continue;
        };
        let review = core::Review {
            verdict: match review.verdict {
                Verdict::Supported => core::Verdict::Supported,
                Verdict::NotSupported => core::Verdict::NotSupported,
                Verdict::Unclear => core::Verdict::Unclear,
            },
            origin: review
                .origin
                .as_deref()
                .map(|id| new_id(&sources, id))
                .transpose()?,
            disputed_by: new_ids(
                &claims,
                &review
                    .disputed_by
                    .iter()
                    .filter(|id| kept.iter().any(|c| &c.id == *id))
                    .cloned()
                    .collect::<Vec<_>>(),
            )?,
        };
        record
            .set_review(
                &report,
                &new_id(&claims, &claim.id)?,
                review,
                Who::Agent("Skeptic"),
            )
            .map_err(failed)?;
    }

    let mut lines = HashMap::new();
    for line in &run.lines {
        let new = core::NewLine {
            text: line.text.clone(),
            claims: new_ids(&claims, &line.claims)?,
            rests_on: new_ids(&lines, &line.rests_on)?,
        };
        let who = match line.linked_by {
            LinkedBy::User => Who::User,
            LinkedBy::Agent => Who::Agent("Analyst"),
        };
        let id = record.add_line(&report, new, who).map_err(failed)?.id;
        // Saved first and then dropped, so the lines under it keep their link.
        if line.dropped {
            record
                .drop_line(&report, &id, true, Who::User)
                .map_err(failed)?;
        }
        lines.insert(line.id.as_str(), id);
    }
    Ok(report)
}

/// For each fallen line with no suggestion that can be offered, asks the Writer
/// for new wording from the saved claims that still hold. Returns how many
/// suggestions were saved.
pub async fn suggest_repairs<T: Transport>(
    models: &Models<T>,
    tier: Tier,
    record: &Record,
    report_id: &str,
) -> Result<usize, Error> {
    let report = record.get(report_id).map_err(failed)?;
    let fallen: Vec<String> = report
        .judge()
        .into_iter()
        .filter(|now| now.state == core::State::Falls && !now.offer_suggestion)
        .map(|now| now.line)
        .collect();

    let sources: Vec<Source> = report
        .sources
        .iter()
        .map(|s| Source {
            id: s.id.clone(),
            title: s.title.clone(),
            retracted: s.notice == core::Notice::Retracted,
        })
        .collect();
    let crossed_out: Vec<String> = report
        .sources
        .iter()
        .filter(|s| s.crossed_out)
        .map(|s| s.id.clone())
        .collect();
    let claims: Vec<Claim> = report
        .claims
        .iter()
        .map(|c| Claim {
            id: c.id.clone(),
            text: c.text.clone(),
            quote: c.quote.clone(),
            source_id: c.source_id.clone(),
            review: c.review.as_ref().map(|r| crate::record::Review {
                // A claim the cross-out rule will not accept is not one to
                // write from. It stays in the list so disputes are still seen.
                verdict: match r.verdict {
                    core::Verdict::Supported if report.holds(&c.id) => Verdict::Supported,
                    core::Verdict::NotSupported => Verdict::NotSupported,
                    _ => Verdict::Unclear,
                },
                origin: r.origin.clone(),
                disputed_by: r.disputed_by.clone(),
            }),
        })
        .collect();
    // With nothing to write from, there is no point in asking.
    if fallen.is_empty() || usable(&claims, &sources, &crossed_out).is_empty() {
        return Ok(0);
    }

    let old: Vec<Line> = report
        .lines
        .iter()
        .map(|l| Line {
            id: l.id.clone(),
            text: l.text.clone(),
            claims: l.claims.clone(),
            ..Line::default()
        })
        .collect();
    let written = write(
        models,
        tier,
        &report.title,
        &claims,
        &sources,
        &crossed_out,
        &old,
        &fallen,
    )
    .await?;

    let mut saved = 0;
    for line in written {
        // No claims means the Writer found nothing to say instead.
        if !fallen.contains(&line.id) || line.claims.is_empty() {
            continue;
        }
        let suggestion = core::Suggestion {
            text: line.text,
            claims: unique(&line.claims),
        };
        record
            .suggest(report_id, &line.id, Some(suggestion), Who::Agent("Writer"))
            .map_err(failed)?;
        saved += 1;
    }
    Ok(saved)
}

/// A long title is only a name, so it can be shortened.
fn cut(title: &str) -> String {
    title.trim().chars().take(MAX_TITLE).collect()
}

fn failed(error: server::Error) -> Error {
    Error::Store(error.to_string())
}

fn new_id(known: &HashMap<&str, String>, old: &str) -> Result<String, Error> {
    known
        .get(old)
        .cloned()
        .ok_or_else(|| Error::BadReply(format!("{old} is not in the record")))
}

/// A model can name the same thing twice, which the record refuses.
fn unique(ids: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in ids {
        if !out.contains(id) {
            out.push(id.clone());
        }
    }
    out
}

fn new_ids(known: &HashMap<&str, String>, old: &[String]) -> Result<Vec<String>, Error> {
    unique(old).iter().map(|id| new_id(known, id)).collect()
}
