//! Work that happens once a day.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use agents::Transport;
use search::Fetch;
use server::{Store, Who, run as blocking};
use tekmerion_core::Notice;

use crate::alerts::Alerts;
use crate::jobs::Jobs;
use crate::mail::{Mail, write};

/// It looks every hour if today's work is done, so a restart or a computer that
/// slept doesn't skip a day.
const LOOK_EVERY: Duration = Duration::from_secs(60 * 60);
const RECHECK: &str = "recheck";

pub async fn back_up_daily(store: Store, folder: PathBuf, alerts: Arc<Alerts>) {
    loop {
        let to = folder.clone();
        match blocking(store.clone(), move |s| s.back_up(&to)).await {
            Ok(Some(file)) => println!("Backup: {}", file.display()),
            Ok(None) => {}
            Err(e) => {
                eprintln!("{e}");
                alerts.send("the daily backup failed", "backup");
            }
        }
        tokio::time::sleep(LOOK_EVERY).await;
    }
}

/// How to reach the users: the mail server and the website's address.
pub struct Post<M> {
    pub mail: M,
    pub site: String,
}

pub async fn check_papers_daily<T, H, M>(
    jobs: Arc<Jobs<T, H>>,
    post: Option<Post<M>>,
    alerts: Arc<Alerts>,
) where
    T: Transport + 'static,
    H: Fetch + 'static,
    M: Mail,
{
    loop {
        match check_papers(&jobs).await {
            Ok(true) => {}
            Ok(false) => alerts.send("the daily retraction check got no answers", "crossref"),
            Err(e) => {
                eprintln!("{e}");
                alerts.send("the daily retraction check failed", "database");
            }
        }
        // Every hour, so a letter that could not go out is tried again.
        if let Some(post) = &post
            && let Err(e) = send_letters(jobs.store(), post).await
        {
            // The details can name a user's address, so they stay in our own log.
            eprintln!("{e}");
            alerts.send("the emails about retractions could not be sent", "mail");
        }
        tokio::time::sleep(LOOK_EVERY).await;
    }
}

/// Looks up every saved paper again, once a day. Answers `false` if Crossref
/// could not be reached at all, and then it is still due.
pub async fn check_papers<T, H>(jobs: &Jobs<T, H>) -> server::Result<bool>
where
    T: Transport + 'static,
    H: Fetch + 'static,
{
    let store = jobs.store();
    if !blocking(store.clone(), |s| s.due(RECHECK)).await? {
        return Ok(true);
    }
    let watched = blocking(store.clone(), |s| s.watched()).await?;
    let mut answers = 0;
    // Sorted by DOI, so a paper in many reports is asked about once.
    for same in watched.chunk_by(|a, b| a.doi == b.doi) {
        let found = jobs.check(&same[0].doi).await;
        if found == Notice::NotChecked {
            continue;
        }
        answers += 1;
        for one in same {
            // "Not in Crossref" says nothing new about a paper it had before.
            let new = found != one.notice
                && (found != Notice::NotFound || one.notice == Notice::NotChecked);
            if !new {
                continue;
            }
            let one = one.clone();
            let save = move |s: Store| {
                let who = Who::Agent("Daily check");
                match s.recheck(&one.report, &one.source, found, who) {
                    // Deleted while we asked.
                    Err(server::Error::Problem(_)) => Ok(()),
                    done => done,
                }
            };
            blocking(store.clone(), save).await?;
        }
    }
    if answers == 0 && !watched.is_empty() {
        return Ok(false);
    }
    blocking(store.clone(), |s| s.done_today(RECHECK)).await?;
    Ok(true)
}

/// Sends each user one email with all their news. One that fails does not stop
/// the others, and is tried again later.
pub async fn send_letters<M: Mail>(store: &Store, post: &Post<M>) -> server::Result<()> {
    let mut failed = None;
    for letter in blocking(store.clone(), |s| s.letters()).await? {
        let off = format!("{}/api/mail/off?key={}", post.site, letter.key);
        let text = write(&letter, &post.site, &off);
        match post.mail.send(&letter.to.email, text, &off).await {
            Ok(()) => blocking(store.clone(), move |s| s.mailed(&letter)).await?,
            Err(why) => failed = Some(why),
        }
    }
    match failed {
        Some(why) => Err(server::Error::Database(format!("mail: {why}"))),
        None => Ok(()),
    }
}
