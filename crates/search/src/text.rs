//! Turns a downloaded PDF or web page into plain text.

use std::time::Duration;

use html2text::render::TrivialDecorator;
use tokio::task::spawn_blocking;
use tokio::time::timeout;

use crate::http::{Fetch, Page};

/// Wide enough that lines are not wrapped inside a sentence.
const WIDTH: usize = 10_000;
/// Some PDFs keep the reader busy for good.
const MAX_READING: Duration = Duration::from_secs(30);

/// Only public web addresses. Links come from search results, so they are not trusted.
pub(crate) fn allowed(url: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(url) else {
        return false;
    };
    let named = url
        .host_str()
        .is_some_and(|h| h.contains('.') && !h.ends_with(".local") && !h.ends_with(".localhost"));
    let is_ip = url.host_str().is_some_and(|h| {
        h.trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .is_ok()
    });
    matches!(url.scheme(), "http" | "https") && named && !is_ip
}

pub async fn read(http: &impl Fetch, url: &str) -> Result<String, String> {
    if !allowed(url) {
        return Err("not a public web address".into());
    }
    let page = http.get(url).await?;
    if page.status != 200 {
        return Err(format!("the page answered {}", page.status));
    }
    // Off the threads that answer other people's requests.
    let text = timeout(MAX_READING, spawn_blocking(move || convert(&page)))
        .await
        .map_err(|_| "the page took too long to read")?
        .map_err(|_| "the page could not be read")??;
    if text.trim().is_empty() {
        return Err("the page holds no text".into());
    }
    Ok(text)
}

fn convert(page: &Page) -> Result<String, String> {
    if page.body.starts_with(b"%PDF") {
        // The PDF reader can panic on a damaged file.
        return std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem(&page.body))
            .map_err(|_| "the PDF could not be read")?
            .map_err(|e| format!("the PDF could not be read: {e}"));
    }
    if page.content_type.contains("html") {
        return html2text::config::with_decorator(TrivialDecorator::new())
            .no_link_wrapping()
            .link_footnotes(false)
            .string_from_read(page.body.as_slice(), WIDTH)
            .map_err(|e| format!("the page could not be read: {e}"));
    }
    if page.content_type.starts_with("text/plain") {
        return Ok(String::from_utf8_lossy(&page.body).into_owned());
    }
    Err("not a PDF or a web page".into())
}
