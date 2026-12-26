//! Puts the agents' work into the team's claim record (`crates/core`, saved by
//! `crates/server`). There a line's text never changes, so a repair is only
//! ever saved as a suggestion.

use std::collections::HashMap;

use server::{Store as Record, User, Who};
use tekmerion_core as core;

use crate::record::{Claim, Line, LinkedBy, Source, Verdict};
use crate::run::{Run, State};
use crate::writer::MAX_TEXT;
use crate::{Error, Models, Search, Tier, Transport, review, usable, write};

// The most the record takes.
const MAX_TITLE: usize = 500;

/// Saves a finished run as a new report and returns its id. The record gives
/// sources, claims and lines its own ids.
pub fn publish(run: &Run, record: &Record) -> Result<String, Error> {
    publish_owned(run, record, None)
}

/// The same, as a report only `owner` can open.
pub fn publish_for(run: &Run, record: &Record, owner: &User) -> Result<String, Error> {
    publish_owned(run, record, Some(owner))
}

fn publish_owned(run: &Run, record: &Record, owner: Option<&User>) -> Result<String, Error> {
    if run.state != State::Done {
        return Err(Error::Store("only a finished run can be published".into()));
    }
    // A run the record would refuse must not leave half a report behind.
    copy(run, &Record::in_memory().map_err(failed)?, None)?;
    copy(run, record, owner)
}

fn copy(run: &Run, record: &Record, owner: Option<&User>) -> Result<String, Error> {
    let title = cut(&run.question);
    let report = match owner {
        Some(owner) => record.create_for(owner, core::Kind::Question, &title, Who::User),
        None => record.create(core::Kind::Question, &title, Who::User),
    }
    .map_err(failed)?
    .id;

    let mut sources = HashMap::new();
    for source in &run.sources {
        let id = save_source(record, &report, source)?;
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
        .filter(|c| fits(c) || run.lines.iter().any(|l| l.claims.contains(&c.id)))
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
            verdict: verdict(review.verdict),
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
    let fallen = fallen(&report);

    let sources: Vec<Source> = report
        .sources
        .iter()
        .map(|s| Source {
            id: s.id.clone(),
            title: s.title.clone(),
            retracted: s.notice == core::Notice::Retracted,
            ..Source::default()
        })
        .collect();
    let crossed_out: Vec<String> = report
        .sources
        .iter()
        .filter(|s| s.crossed_out)
        .map(|s| s.id.clone())
        .collect();
    let claims = claims_of(&report);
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

/// What a search for new proof came to.
#[derive(Debug, PartialEq)]
pub struct Proof {
    /// Suggestions saved.
    pub suggested: usize,
    /// Fallen lines that still have nothing to offer. The user decides on these.
    pub left: Vec<String>,
}

/// Looks for new wording for each fallen line: first from the claims already
/// saved, then from new papers. What it finds is saved in the record as it goes,
/// so a stopped search can carry on. A line's own text never changes.
pub async fn find_proof<T: Transport, S: Search>(
    models: &Models<T>,
    tier: Tier,
    search: &S,
    record: &Record,
    report_id: &str,
) -> Result<Proof, Error> {
    // Reviews left over from a search that was stopped.
    review_new(models, record, report_id).await?;
    let mut suggested = suggest_repairs(models, tier, record, report_id).await?;
    let report = record.get(report_id).map_err(failed)?;
    let mut left = fallen(&report);
    if !left.is_empty() {
        let targets: Vec<String> = report
            .lines
            .iter()
            .filter(|l| left.contains(&l.id))
            .map(|l| l.text.clone())
            .collect();
        let (sources, claims) = search.find(&targets).await?;
        add_findings(record, report_id, &sources, &claims)?;
        let what = format!(
            "Searched for new proof for {}. Papers: {}",
            left.join(", "),
            sources.len()
        );
        record
            .note(report_id, Who::Agent("Discovery"), &what)
            .map_err(failed)?;
        review_new(models, record, report_id).await?;
        suggested += suggest_repairs(models, tier, record, report_id).await?;
        left = fallen(&record.get(report_id).map_err(failed)?);
    }
    Ok(Proof { suggested, left })
}

/// The lines that fell and have no suggestion that can be offered.
fn fallen(report: &core::Report) -> Vec<String> {
    report
        .judge()
        .into_iter()
        .filter(|now| now.state == core::State::Falls && !now.offer_suggestion)
        .map(|now| now.line)
        .collect()
}

fn claims_of(report: &core::Report) -> Vec<Claim> {
    let review = |claim: &core::Claim| {
        let review = claim.review.as_ref()?;
        Some(crate::record::Review {
            // A claim the cross-out rule will not accept is not one to write
            // from. It stays in the list so disputes are still seen.
            verdict: match review.verdict {
                core::Verdict::Supported if report.holds(&claim.id) => Verdict::Supported,
                core::Verdict::NotSupported => Verdict::NotSupported,
                _ => Verdict::Unclear,
            },
            origin: review.origin.clone(),
            disputed_by: review.disputed_by.clone(),
        })
    };
    let claim = |c: &core::Claim| Claim {
        id: c.id.clone(),
        text: c.text.clone(),
        quote: c.quote.clone(),
        source_id: c.source_id.clone(),
        review: review(c),
    };
    report.claims.iter().map(claim).collect()
}

/// Asks the Skeptic about every claim nobody has checked yet.
async fn review_new<T: Transport>(
    models: &Models<T>,
    record: &Record,
    report_id: &str,
) -> Result<(), Error> {
    let report = record.get(report_id).map_err(failed)?;
    let mut claims = claims_of(&report);
    let before: Vec<bool> = claims.iter().map(|c| c.review.is_some()).collect();
    let outcome = review(models, &mut claims).await;
    // The ones finished before a failure are kept.
    for (claim, had) in claims.iter().zip(before) {
        let Some(review) = claim.review.as_ref().filter(|_| !had) else {
            continue;
        };
        let review = core::Review {
            verdict: verdict(review.verdict),
            origin: review.origin.clone(),
            disputed_by: unique(&review.disputed_by),
        };
        record
            .set_review(report_id, &claim.id, review, Who::Agent("Skeptic"))
            .map_err(failed)?;
    }
    outcome
}

/// Saves what a search found, without saving a paper or a quote twice.
fn add_findings(
    record: &Record,
    report_id: &str,
    sources: &[Source],
    claims: &[Claim],
) -> Result<(), Error> {
    let report = record.get(report_id).map_err(failed)?;
    let mut ids = HashMap::new();
    for source in sources {
        let known = report.sources.iter().find(|s| {
            (s.doi.is_some() && s.doi == source.doi) || (s.url.is_some() && s.url == source.url)
        });
        let id = match known {
            Some(s) => {
                save_notice(record, report_id, &s.id, source)?;
                s.id.clone()
            }
            None => save_source(record, report_id, source)?,
        };
        ids.insert(source.id.as_str(), id);
    }
    for claim in claims.iter().filter(|c| fits(c)) {
        let source_id = new_id(&ids, &claim.source_id)?;
        let known = |c: &core::Claim| c.source_id == source_id && c.quote == claim.quote;
        if report.claims.iter().any(known) {
            continue;
        }
        let new = core::NewClaim {
            source_id,
            text: claim.text.clone(),
            quote: claim.quote.clone(),
        };
        record
            .add_claim(report_id, new, Who::Agent("Extractor"))
            .map_err(failed)?;
    }
    Ok(())
}

/// Saves a paper with what is known about it, and says so if it was not read.
fn save_source(record: &Record, report_id: &str, source: &Source) -> Result<String, Error> {
    let bare = core::NewSource {
        title: match cut(&source.title) {
            blank if blank.is_empty() => "Untitled".into(),
            title => title,
        },
        ..core::NewSource::default()
    };
    let with_doi = core::NewSource {
        doi: source.doi.clone(),
        ..bare.clone()
    };
    let full = core::NewSource {
        authors: source.authors.clone(),
        year: source.year,
        url: source.url.clone(),
        ..with_doi.clone()
    };
    let who = Who::Agent("Discovery");
    // The details come from search results. A bad one is left out, and does not
    // cost the user the paper.
    let id = record
        .add_source(report_id, full, who)
        .or_else(|_| record.add_source(report_id, with_doi, who))
        .or_else(|_| record.add_source(report_id, bare, who))
        .map_err(failed)?
        .id;
    save_notice(record, report_id, &id, source)?;
    if let Some(problem) = &source.problem {
        let what = format!("{id} was found but not used: {problem}");
        record
            .note(report_id, Who::Agent("Extractor"), &what)
            .map_err(failed)?;
    }
    Ok(id)
}

/// "Not checked" is what the record says already, so that is never saved.
fn save_notice(record: &Record, report_id: &str, id: &str, source: &Source) -> Result<(), Error> {
    let notice = match source.retracted {
        true => core::Notice::Retracted,
        false => source.notice,
    };
    if notice != core::Notice::NotChecked {
        record
            .set_notice(report_id, id, notice, None, Who::Agent("Discovery"))
            .map_err(failed)?;
    }
    Ok(())
}

fn fits(claim: &Claim) -> bool {
    !claim.text.trim().is_empty()
        && claim.text.chars().count() <= MAX_TEXT
        && claim.quote.chars().count() <= MAX_TEXT
}

fn verdict(verdict: Verdict) -> core::Verdict {
    match verdict {
        Verdict::Supported => core::Verdict::Supported,
        Verdict::NotSupported => core::Verdict::NotSupported,
        Verdict::Unclear => core::Verdict::Unclear,
    }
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
