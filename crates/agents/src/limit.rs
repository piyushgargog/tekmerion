//! Keeps one model within its per-minute and per-day limits.
//!
//! Counts live in memory, so a restart starts from zero. The provider still
//! enforces the real daily limit.

use std::collections::VecDeque;
use std::time::Duration;

use tokio::sync::Mutex;
use tokio::time::{Instant, sleep};

use crate::Error;

const MINUTE: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub requests_per_minute: usize,
    pub tokens_per_minute: u64,
    pub requests_per_day: u64,
    pub tokens_per_day: Option<u64>,
}

#[derive(Default)]
struct Used {
    /// (id, when, tokens) for the last minute
    recent: VecDeque<(u64, Instant, u64)>,
    requests: u64,
    tokens: u64,
}

pub struct Limiter {
    limits: Limits,
    used: Mutex<Used>,
}

impl Limiter {
    pub fn new(limits: Limits) -> Self {
        Self {
            limits,
            used: Mutex::default(),
        }
    }

    /// Waits until a request of about `tokens` fits, then counts it.
    /// Returns an id to pass to `settle`.
    pub async fn reserve(&self, tokens: u64) -> Result<u64, Error> {
        let limits = self.limits;
        if tokens > limits.tokens_per_minute {
            return Err(Error::LimitReached(format!(
                "one request of about {tokens} tokens is over the {} a minute limit",
                limits.tokens_per_minute
            )));
        }
        // Held while waiting, so callers queue up in order.
        let mut used = self.used.lock().await;
        if used.requests >= limits.requests_per_day
            || limits
                .tokens_per_day
                .is_some_and(|day| used.tokens + tokens > day)
        {
            return Err(Error::LimitReached(
                "this run has used up the free daily limit".into(),
            ));
        }
        loop {
            let now = Instant::now();
            while used.recent.front().is_some_and(|r| now - r.1 >= MINUTE) {
                used.recent.pop_front();
            }
            let in_window: u64 = used.recent.iter().map(|r| r.2).sum();
            if used.recent.len() < limits.requests_per_minute
                && in_window + tokens <= limits.tokens_per_minute
            {
                used.requests += 1;
                used.tokens += tokens;
                let id = used.requests;
                used.recent.push_back((id, now, tokens));
                return Ok(id);
            }
            let oldest = used.recent.front().map_or(now, |r| r.1);
            sleep(MINUTE - (now - oldest)).await;
        }
    }

    /// Replaces the estimate with the real token count.
    pub async fn settle(&self, id: u64, actual: u64) {
        let mut used = self.used.lock().await;
        if let Some(entry) = used.recent.iter_mut().find(|r| r.0 == id) {
            let estimate = entry.2;
            entry.2 = actual;
            used.tokens = used.tokens - estimate + actual;
        }
    }
}
