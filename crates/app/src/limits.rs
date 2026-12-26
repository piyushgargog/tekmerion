//! Counts what the AI costs, and stops before a limit is passed.

use agents::{Reply, Transport};
use serde_json::{Value, json};
use server::Store;

tokio::task_local! {
    /// The job the current task works on, so each request is charged to it.
    pub static JOB: String;
}

/// In tokens, in and out together.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub report: i64,
    pub day: i64,
}

impl Default for Limits {
    /// A report with 5 parts and 20 papers takes up to about 500,000.
    fn default() -> Self {
        Self {
            report: 1_000_000,
            day: 5_000_000,
        }
    }
}

impl Limits {
    /// What to tell the user, if nothing more may be spent.
    pub fn reached(&self, store: &Store, job: &str) -> server::Result<Option<String>> {
        let (report, day) = store.spent(job)?;
        Ok(if report >= self.report {
            Some("This report has used all the AI budget one report gets.".to_string())
        } else if day >= self.day {
            Some("Today's AI budget is used up. Carry on tomorrow.".to_string())
        } else {
            None
        })
    }
}

/// The network to the AI providers, with a meter on it.
pub struct Metered<T> {
    pub inner: T,
    pub store: Store,
    pub limits: Limits,
}

impl<T: Transport> Transport for Metered<T> {
    async fn post(
        &self,
        url: &str,
        headers: &[(&str, String)],
        body: &Value,
    ) -> Result<Reply, String> {
        let job = JOB
            .try_with(Clone::clone)
            .map_err(|_| "an AI request outside a job".to_string())?;
        let reached = self.limits.reached(&self.store, &job);
        if let Some(why) = reached.map_err(|e| e.to_string())? {
            // The shape a provider uses for "do not try again".
            return Ok(Reply {
                status: 429,
                retry_after: None,
                body: json!({ "error": { "code": "quota_exceeded", "message": why } }),
            });
        }
        let reply = self.inner.post(url, headers, body).await?;
        if reply.status == 200 {
            // With no count in the answer, a rough one on the high side.
            let rough = (body.to_string().len() + reply.body.to_string().len()) as u64 / 3;
            let used = reply.body["usage"]["total_tokens"]
                .as_u64()
                .unwrap_or(rough);
            // The answer is paid for, so it is used even if this can't be saved.
            if let Err(e) = self.store.spend(&job, used) {
                eprintln!("could not save what a request cost: {e}");
            }
        }
        Ok(reply)
    }
}
