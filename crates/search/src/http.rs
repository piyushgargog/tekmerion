//! The one way this crate reaches the network, so tests can fake it.

use std::future::Future;
use std::time::Duration;

use reqwest::redirect::Policy;

use crate::text::allowed;

/// Larger downloads are refused. Papers are far smaller than this.
const MAX_BYTES: usize = 20 * 1024 * 1024;
const MAX_REDIRECTS: usize = 10;

pub struct Page {
    pub status: u16,
    /// Lower case, empty when the server sent none.
    pub content_type: String,
    pub retry_after: Option<Duration>,
    pub body: Vec<u8>,
}

pub trait Fetch: Send + Sync {
    /// `Err` means no answer arrived at all.
    fn get(&self, url: &str) -> impl Future<Output = Result<Page, String>> + Send;
}

pub struct Web(reqwest::Client);

impl Web {
    pub fn new() -> Result<Self, String> {
        reqwest::Client::builder()
            .user_agent("tekmerion/0.1 (https://github.com/piyushgargog/tekmerion)")
            .timeout(Duration::from_secs(30))
            // A page may not send us on to an address on our own network.
            .redirect(Policy::custom(|to| {
                if to.previous().len() >= MAX_REDIRECTS || !allowed(to.url().as_str()) {
                    to.stop()
                } else {
                    to.follow()
                }
            }))
            .build()
            .map(Self)
            .map_err(|e| e.to_string())
    }
}

impl Fetch for Web {
    async fn get(&self, url: &str) -> Result<Page, String> {
        // Errors drop the address, because it can carry an API key.
        let fail = |e: reqwest::Error| e.without_url().to_string();
        let mut reply = self.0.get(url).send().await.map_err(fail)?;
        let header = |name: &str| {
            reply
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        };
        let content_type = header("content-type").unwrap_or_default().to_lowercase();
        let retry_after = header("retry-after")
            .and_then(|v| v.parse().ok())
            .map(Duration::from_secs);
        let status = reply.status().as_u16();
        let mut body = Vec::new();
        while let Some(chunk) = reply.chunk().await.map_err(fail)? {
            if body.len() + chunk.len() > MAX_BYTES {
                return Err("the page is too large".into());
            }
            body.extend_from_slice(&chunk);
        }
        Ok(Page {
            status,
            content_type,
            retry_after,
            body,
        })
    }
}

/// Percent-encodes one value for a query or a path.
pub(crate) fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}
