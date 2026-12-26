//! Asks Crossref whether a paper was retracted. Plain code, no AI.
//!
//! The rules match `readNotice` in `prototype/draft.js`.

use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde_json::Value;
use tokio::sync::Mutex;
use tokio::time::{Instant, sleep, sleep_until};

use crate::http::{Fetch, encode};

/// Keeps under 5 requests a second.
const GAP: Duration = Duration::from_millis(220);
const MAX_TRIES: u32 = 3;
const MAX_WAIT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Retracted,
    /// The record is a retraction notice, not the paper.
    Notice,
    /// An expression of concern, or a partial retraction.
    Concern,
    Corrected,
    /// Crossref lists nothing against it.
    Clear,
    NotChecked(Why),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    NoDoi,
    NotInCrossref,
    Unreachable,
    BadReply,
}

#[derive(Default)]
pub struct Crossref {
    /// When the next request may go. Held during a request, so they go one at a time.
    next: Mutex<Option<Instant>>,
}

impl Crossref {
    pub async fn check(&self, http: &impl Fetch, doi: Option<&str>) -> Status {
        let Some(doi) = doi.map(str::trim).filter(|d| !d.is_empty()) else {
            return Status::NotChecked(Why::NoDoi);
        };
        let url = format!("https://api.crossref.org/works/{}", encode(doi));
        let mut next = self.next.lock().await;
        let mut tries = 1;
        loop {
            if let Some(at) = *next {
                sleep_until(at).await;
            }
            let reply = http.get(&url).await;
            *next = Some(Instant::now() + GAP);
            let wait = match reply {
                Ok(page) if page.status == 200 => return read(&page.body),
                Ok(page) if page.status == 404 => return Status::NotChecked(Why::NotInCrossref),
                Ok(page) if page.status == 429 || page.status >= 500 => page.retry_after,
                Ok(_) => return Status::NotChecked(Why::BadReply),
                Err(_) => None,
            };
            if tries == MAX_TRIES {
                return Status::NotChecked(Why::Unreachable);
            }
            let wait = wait.unwrap_or(Duration::from_secs(2 * u64::from(tries)));
            sleep(wait.min(MAX_WAIT)).await;
            tries += 1;
        }
    }
}

fn read(body: &[u8]) -> Status {
    let reply: Value = serde_json::from_slice(body).unwrap_or_default();
    let work = &reply["message"];
    if !work.is_object() {
        return Status::NotChecked(Why::BadReply);
    }
    let types: Vec<String> = work["updated-by"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|u| u["type"].as_str())
        .map(str::to_lowercase)
        .collect();
    notice(&types, work["title"][0].as_str().unwrap_or("").trim())
}

fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("a fixed pattern")
}

// Crossref's data holds spelling slips such as "retration".
static RETRACTION: LazyLock<Regex> =
    LazyLock::new(|| pattern("retract|retrat|retrac|withdraw|remov"));
// Some publishers only change the title.
static RETRACTED_TITLE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)^\W*(?:retracted|withdrawn|removed)(?:\s+(?:article|paper|chapter|study|manuscript))?\s*[:\])–—-]",
    )
});
static SHOUTED_TITLE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\W*RETRACTED\b"));
static NOTICE_TITLE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)^\W*(?:statement of |notice of )?(?:retraction|withdrawal)(?:\s+(?:notice|note|statement))?\s*(?:$|[:.\])–—-]|(?:to|of)\b)",
    )
});

fn notice(types: &[String], title: &str) -> Status {
    let any = |test: fn(&str) -> bool| types.iter().any(|t| test(t));
    if any(|t| RETRACTION.is_match(t) && !t.contains("partial"))
        || RETRACTED_TITLE.is_match(title)
        || SHOUTED_TITLE.is_match(title)
    {
        Status::Retracted
    } else if NOTICE_TITLE.is_match(title) {
        Status::Notice
    } else if any(|t| t.contains("concern") || t.contains("partial")) {
        Status::Concern
    } else if any(|t| t.contains("correct") || t.contains("corrig") || t.starts_with("err")) {
        Status::Corrected
    } else {
        Status::Clear
    }
}
