//! Finds papers on arXiv and OpenAlex, and drops copies of the same paper.

use std::time::Duration;

use tokio::sync::Mutex;
use tokio::time::{Instant, sleep_until};

use crate::http::Fetch;
use crate::paper::Paper;
use crate::{arxiv, openalex};

const MAX_WORDS: usize = 8;
/// Words that only narrow a search by accident.
const SKIP: [&str; 24] = [
    "a", "an", "and", "are", "as", "at", "be", "by", "can", "do", "does", "for", "from", "how",
    "in", "is", "of", "on", "or", "the", "to", "what", "with", "not",
];

#[derive(Default)]
pub struct Discovery {
    pub openalex_key: Option<String>,
    /// When arXiv may be asked again. Held during a request.
    arxiv_next: Mutex<Option<Instant>>,
}

impl Discovery {
    pub fn new(openalex_key: Option<String>) -> Self {
        Self {
            openalex_key,
            ..Self::default()
        }
    }

    /// Up to `limit` papers for a question, or for a fallen line that needs new
    /// proof. Fails only when neither service answers.
    pub async fn find(
        &self,
        http: &impl Fetch,
        query: &str,
        limit: usize,
    ) -> Result<Vec<Paper>, String> {
        let words = words(query);
        if words.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let (first, second) = tokio::join!(
            self.arxiv(http, &words, limit),
            get(
                http,
                "OpenAlex",
                openalex::url(&words, limit, self.openalex_key.as_deref())
            ),
        );
        let second = second.and_then(|body| openalex::read(&body));
        let (first, second) = match (first, second) {
            (Err(a), Err(b)) => return Err(format!("{a}; {b}")),
            (a, b) => (a.unwrap_or_default(), b.unwrap_or_default()),
        };
        let mut papers = merge(interleave(second, first));
        // Stable, so the services' own order holds. Web pages are cut first.
        papers.sort_by_key(|p| p.kind);
        papers.truncate(limit);
        Ok(papers)
    }

    async fn arxiv(
        &self,
        http: &impl Fetch,
        words: &[&str],
        limit: usize,
    ) -> Result<Vec<Paper>, String> {
        let mut next = self.arxiv_next.lock().await;
        if let Some(at) = *next {
            sleep_until(at).await;
        }
        let reply = get(http, "arXiv", arxiv::url(words, limit)).await;
        *next = Some(Instant::now() + arxiv::GAP);
        arxiv::read(&reply?)
    }
}

async fn get(http: &impl Fetch, who: &str, url: String) -> Result<Vec<u8>, String> {
    for last in [false, true] {
        let page = http.get(&url).await.map_err(|e| format!("{who}: {e}"))?;
        match page.status {
            200 => return Ok(page.body),
            429 if !last => {
                let wait = page.retry_after.unwrap_or(Duration::from_secs(3));
                tokio::time::sleep(wait.min(Duration::from_secs(10))).await;
            }
            status => return Err(format!("{who} answered {status}")),
        }
    }
    unreachable!("the second try always returns")
}

fn words(query: &str) -> Vec<&str> {
    query
        .split(|c: char| !c.is_alphanumeric() && c != '-')
        .map(|w| w.trim_matches('-'))
        .filter(|w| !w.is_empty() && !SKIP.contains(&w.to_lowercase().as_str()))
        .take(MAX_WORDS)
        .collect()
}

fn interleave(a: Vec<Paper>, b: Vec<Paper>) -> Vec<Paper> {
    let (mut a, mut b) = (a.into_iter(), b.into_iter());
    let mut out = Vec::new();
    loop {
        let (x, y) = (a.next(), b.next());
        if x.is_none() && y.is_none() {
            return out;
        }
        out.extend(x);
        out.extend(y);
    }
}

fn title_key(title: &str) -> String {
    title
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn same(a: &Paper, b: &Paper) -> bool {
    let both = |x: &Option<String>, y: &Option<String>| x.is_some() && x == y;
    if both(&a.doi, &b.doi) || both(&a.arxiv_id, &b.arxiv_id) {
        return true;
    }
    if a.doi.is_some() && b.doi.is_some() {
        return false;
    }
    // A shared title is enough only with a shared first author's surname.
    let surname = |p: &Paper| {
        p.authors
            .first()
            .and_then(|n| n.split_whitespace().last())
            .map(str::to_lowercase)
    };
    title_key(&a.title) == title_key(&b.title) && both(&surname(a), &surname(b))
}

/// Keeps the first copy, and fills its gaps from later ones.
fn merge(papers: Vec<Paper>) -> Vec<Paper> {
    let mut out: Vec<Paper> = Vec::new();
    for paper in papers {
        let Some(kept) = out.iter_mut().find(|k| same(k, &paper)) else {
            out.push(paper);
            continue;
        };
        // A published DOI lets Crossref check the paper.
        if kept.doi.is_none() && paper.doi.is_some() {
            kept.doi = paper.doi;
            kept.link = paper.link;
        }
        kept.arxiv_id = kept.arxiv_id.take().or(paper.arxiv_id);
        kept.pdf = kept.pdf.take().or(paper.pdf);
        kept.year = kept.year.or(paper.year);
        kept.kind = kept.kind.min(paper.kind);
    }
    out
}
