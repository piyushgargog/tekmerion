//! The network, behind a trait so tests can fake it.

use std::future::Future;
use std::time::Duration;

use serde_json::{Value, json};

pub struct Reply {
    pub status: u16,
    pub retry_after: Option<Duration>,
    pub body: Value,
}

pub trait Transport: Send + Sync {
    /// An `Err` means no answer arrived at all.
    fn post(
        &self,
        url: &str,
        headers: &[(&str, String)],
        body: &Value,
    ) -> impl Future<Output = Result<Reply, String>> + Send;
}

#[derive(Default)]
pub struct Http(reqwest::Client);

impl Transport for Http {
    fn post(
        &self,
        url: &str,
        headers: &[(&str, String)],
        body: &Value,
    ) -> impl Future<Output = Result<Reply, String>> + Send {
        let mut request = self
            .0
            .post(url)
            .timeout(Duration::from_secs(120))
            .header("User-Agent", "tekmerion/0.1")
            .json(body);
        for (name, value) in headers {
            request = request.header(*name, value);
        }
        async move {
            let response = request.send().await.map_err(|e| e.to_string())?;
            let status = response.status().as_u16();
            let retry_after = response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<f64>().ok())
                .and_then(|s| Duration::try_from_secs_f64(s).ok());
            let text = response.text().await.map_err(|e| e.to_string())?;
            let body = serde_json::from_str(&text).unwrap_or_else(|_| {
                let start: String = text.chars().take(300).collect();
                json!({ "error": { "message": start } })
            });
            Ok(Reply {
                status,
                retry_after,
                body,
            })
        }
    }
}
