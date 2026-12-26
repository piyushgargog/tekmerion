//! Tells the team when something breaks. Never holds a user's text or a key:
//! only fixed words and the id of a job.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::json;

/// The same problem is sent once in this time, however often it happens.
const QUIET: Duration = Duration::from_secs(30 * 60);

pub struct Alerts {
    /// A webhook, such as one from Slack or Discord.
    url: Option<String>,
    client: reqwest::Client,
    sent: Mutex<HashMap<&'static str, Instant>>,
}

impl Alerts {
    pub fn new(url: Option<String>) -> Self {
        Self {
            url,
            client: reqwest::Client::new(),
            sent: Mutex::default(),
        }
    }

    pub fn send(&self, what: &'static str, id: &str) {
        eprintln!("{what} ({id})");
        let Some(url) = &self.url else { return };
        {
            let mut sent = self.sent.lock().unwrap_or_else(|e| e.into_inner());
            if sent.get(what).is_some_and(|at| at.elapsed() < QUIET) {
                return;
            }
            sent.insert(what, Instant::now());
        }
        let text = format!("Tekmerion: {what} ({id})");
        // Slack reads `text` and Discord reads `content`.
        let request = self
            .client
            .post(url)
            .timeout(Duration::from_secs(10))
            .json(&json!({ "text": text, "content": text }));
        tokio::spawn(async move {
            // The address is a secret, so it stays out of the log.
            if let Err(e) = request.send().await.and_then(|r| r.error_for_status()) {
                eprintln!("could not send an alert: {}", e.without_url());
            }
        });
    }
}
