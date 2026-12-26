//! A fake network and tokio's paused clock. No keys, no real calls.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agents::{Error, Keys, Limiter, Limits, Models, Reply, Tier, Transport};
use serde_json::{Value, json};
use tokio::time::Instant;

type Answer = Result<(u16, Option<u64>, Value), String>;
type Replies = VecDeque<Answer>;

#[derive(Clone, Default)]
struct Fake {
    replies: Arc<Mutex<Replies>>,
    sent: Arc<Mutex<Vec<Value>>>,
}

impl Transport for Fake {
    async fn post(
        &self,
        _url: &str,
        _headers: &[(&str, String)],
        body: &Value,
    ) -> Result<Reply, String> {
        self.sent.lock().unwrap().push(body.clone());
        let next = self.replies.lock().unwrap().pop_front();
        next.expect("one reply for each request")
            .map(|(status, retry, body)| Reply {
                status,
                retry_after: retry.map(Duration::from_secs),
                body,
            })
    }
}

fn setup(replies: Vec<Answer>) -> (Fake, Models<Fake>) {
    let fake = Fake::default();
    fake.replies.lock().unwrap().extend(replies);
    let keys = Keys {
        gemini: Some("test-g".into()),
        groq: Some("test-q".into()),
    };
    (fake.clone(), Models::new(fake, keys))
}

fn gemini_ok() -> Answer {
    Ok((
        200,
        None,
        json!({
            "status": "completed",
            "usage": { "total_tokens": 30 },
            "steps": [
                { "type": "thought" },
                { "type": "model_output", "content": [{ "type": "text", "text": "ready" }] },
            ],
        }),
    ))
}

fn groq_ok(content: Value, tokens: u64) -> Answer {
    Ok((
        200,
        None,
        json!({
            "choices": [{ "message": { "content": content.to_string() }, "finish_reason": "stop" }],
            "usage": { "total_tokens": tokens },
        }),
    ))
}

fn fail(status: u16, retry: Option<u64>, code: &str) -> Answer {
    Ok((status, retry, json!({ "error": { "code": code } })))
}

#[tokio::test]
async fn both_providers_answer() {
    let (fake, models) = setup(vec![gemini_ok(), groq_ok(json!({ "ok": true }), 50)]);
    let text = models
        .generate(Tier::Lite, Some("be short"), "hi")
        .await
        .unwrap();
    assert_eq!(text, "ready");
    assert_eq!(models.check("json please").await.unwrap()["ok"], true);
    let sent = fake.sent.lock().unwrap();
    assert_eq!(sent[0]["store"], false);
    assert_eq!(sent[0]["system_instruction"], "be short");
    assert_eq!(sent[0]["model"], "gemini-3.5-flash-lite");
}

#[tokio::test]
async fn missing_key_sends_nothing() {
    let fake = Fake::default();
    let models = Models::new(fake.clone(), Keys::default());
    let error = models.check("hi").await.unwrap_err();
    assert!(matches!(error, Error::MissingKey("GROQ_API_KEY")));
    assert!(fake.sent.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn waits_as_told_then_retries() {
    let (_, models) = setup(vec![fail(429, Some(7), "rate"), gemini_ok()]);
    let start = Instant::now();
    models.generate(Tier::Lite, None, "hi").await.unwrap();
    assert_eq!(start.elapsed().as_secs(), 7);
}

#[tokio::test(start_paused = true)]
async fn backs_off_on_network_error_and_503() {
    let (_, models) = setup(vec![
        Err("offline".into()),
        fail(503, None, ""),
        gemini_ok(),
    ]);
    let start = Instant::now();
    models.generate(Tier::Lite, None, "hi").await.unwrap();
    assert_eq!(start.elapsed().as_secs(), 2 + 4);
}

#[tokio::test]
async fn daily_quota_long_waits_and_bad_keys_are_not_retried() {
    for reply in [
        fail(429, None, "quota_exceeded"),
        fail(429, Some(3600), "rate"),
        fail(401, None, "auth"),
    ] {
        let (fake, models) = setup(vec![reply]);
        models.generate(Tier::Lite, None, "hi").await.unwrap_err();
        assert_eq!(fake.sent.lock().unwrap().len(), 1);
    }
}

#[tokio::test(start_paused = true)]
async fn stays_under_requests_per_minute() {
    let (_, models) = setup((0..6).map(|_| gemini_ok()).collect());
    let start = Instant::now();
    for _ in 0..6 {
        models.generate(Tier::Flash, None, "hi").await.unwrap();
    }
    assert_eq!(start.elapsed().as_secs(), 60);
}

#[tokio::test(start_paused = true)]
async fn stays_under_tokens_per_minute() {
    let (_, models) = setup(vec![groq_ok(json!({}), 7_000), groq_ok(json!({}), 50)]);
    let start = Instant::now();
    models.check("hi").await.unwrap();
    models.check("hi").await.unwrap();
    assert_eq!(start.elapsed().as_secs(), 60);
}

#[tokio::test]
async fn grouped_checks_keep_order_and_never_guess() {
    // Three groups for 25 items. Item 3 is left out, and 99 is made up.
    let rows = |range: std::ops::Range<usize>| {
        let mut rows: Vec<Value> = range
            .filter(|n| *n != 3)
            .rev()
            .map(|n| json!({ "n": n, "answer": n }))
            .collect();
        rows.push(json!({ "n": 99, "answer": "made up" }));
        groq_ok(json!({ "answers": rows }), 100)
    };
    let (fake, models) = setup(vec![rows(0..10), rows(10..20), rows(20..25)]);
    let items: Vec<Value> = (0..25).map(|i| json!({ "id": i })).collect();
    let mut answers = vec![None; items.len()];
    models
        .check_many("Echo the id.", &items, &mut answers)
        .await
        .unwrap();
    assert_eq!(fake.sent.lock().unwrap().len(), 3);
    for (n, answer) in answers.iter().enumerate() {
        assert_eq!(*answer, (n != 3).then(|| json!(n)));
    }
}

#[tokio::test]
async fn a_later_failure_keeps_the_finished_answers() {
    let first: Vec<Value> = (0..10).map(|n| json!({ "n": n, "answer": n })).collect();
    let (_, models) = setup(vec![
        groq_ok(json!({ "answers": first }), 100),
        fail(429, None, "quota_exceeded"),
    ]);
    let items: Vec<Value> = (0..12).map(|i| json!({ "id": i })).collect();
    let mut answers = vec![None; items.len()];
    let error = models
        .check_many("Echo the id.", &items, &mut answers)
        .await
        .unwrap_err();
    assert!(matches!(error, Error::LimitReached(_)));
    assert_eq!(answers.iter().flatten().count(), 10);
}

#[tokio::test]
async fn an_item_too_long_to_send_is_skipped_and_the_rest_are_checked() {
    let (fake, models) = setup(vec![groq_ok(
        json!({ "answers": [{ "n": 1, "answer": "yes" }] }),
        100,
    )]);
    let items = [
        json!({ "quote": "word ".repeat(6_000) }),
        json!({ "quote": "q" }),
    ];
    let mut answers = vec![None; 2];
    models
        .check_many("Check.", &items, &mut answers)
        .await
        .unwrap();
    assert_eq!(fake.sent.lock().unwrap().len(), 1);
    assert_eq!(answers, [None, Some(json!("yes"))]);
}

#[tokio::test(start_paused = true)]
async fn the_daily_count_starts_again_after_a_day() {
    let limiter = Limiter::new(Limits {
        requests_per_minute: 5,
        tokens_per_minute: 100,
        requests_per_day: 1,
        tokens_per_day: None,
    });
    limiter.reserve(1).await.unwrap();
    assert!(limiter.reserve(1).await.is_err());
    tokio::time::sleep(Duration::from_secs(25 * 3600)).await;
    assert!(limiter.reserve(1).await.is_ok());
}
