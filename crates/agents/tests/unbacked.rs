//! Lines and claims the record would get wrong, or refuse.

use std::collections::VecDeque;
use std::sync::Mutex;

use agents::*;
use serde_json::{Value, json};
use server::Store as Record;
use tekmerion_core::State as Now;

struct Fake(Mutex<VecDeque<Value>>);

impl Transport for Fake {
    async fn post(&self, _: &str, _: &[(&str, String)], _: &Value) -> Result<Reply, String> {
        let content = self.0.lock().unwrap().pop_front().expect("a reply");
        Ok(Reply {
            status: 200,
            retry_after: None,
            body: json!({ "status": "completed", "steps": [{ "type": "model_output",
                    "content": [{ "type": "text", "text": content.to_string() }] }] }),
        })
    }
}

fn models(replies: Vec<Value>) -> Models<Fake> {
    let keys = Keys {
        gemini: Some("test".into()),
        groq: Some("test".into()),
    };
    Models::new(Fake(Mutex::new(replies.into())), keys)
}

fn claim(id: &str) -> Claim {
    Claim {
        id: id.into(),
        text: format!("claim {id}"),
        quote: "q".into(),
        source_id: format!("s-{id}"),
        review: Some(Review {
            verdict: Verdict::Supported,
            origin: None,
            disputed_by: Vec::new(),
        }),
    }
}

fn line(id: &str, claim: &str) -> Line {
    Line {
        id: id.into(),
        text: format!("line {id}"),
        claims: vec![claim.into()],
        ..Line::default()
    }
}

struct Nothing;

impl Search for Nothing {
    async fn find(&self, _: &[String]) -> Result<(Vec<Source>, Vec<Claim>), Error> {
        Ok((Vec::new(), Vec::new()))
    }
}

fn finished() -> Run {
    let mut run = Run::new("r", "q", vec!["p".into()]);
    run.sources = ["s-a", "s-b"]
        .map(|id| Source {
            id: id.into(),
            title: id.into(),
            retracted: false,
            ..Source::default()
        })
        .into();
    run.claims = vec![claim("a"), claim("b")];
    run.lines = vec![line("l1", "a"), line("l2", "b")];
    run.state = State::Done;
    run
}

/// l2 loses its only source, nothing is about it, and the Analyst links it to l1.
#[tokio::test]
async fn a_line_nothing_backs_does_not_stand() {
    let team = Team {
        models: models(vec![
            json!({ "lines": [{ "id": "l2", "text": "", "claims": [] }] }),
            json!({ "links": [{ "id": "l2", "rests_on": ["l1"] }] }),
        ])
        .into(),
        search: Nothing,
        writer: Tier::Lite,
    };
    let mut run = finished();
    assert!(run.cross_out("s-b", &["l2".into()]));
    advance(&mut run, &team, &Store::in_memory().unwrap())
        .await
        .unwrap();
    assert_eq!(run.state, State::Done);
    assert!(run.lines[1].unbacked);
    let record = Record::in_memory().unwrap();
    let id = publish(&run, &record).unwrap();
    let now = record.get(&id).unwrap().judge();
    assert_ne!(now[1].state, Now::Stands, "{:?}", now[1]);
}

/// A blank or over-long line would leave a finished run that can never be published.
#[tokio::test]
async fn the_writer_cannot_return_a_line_the_record_refuses() {
    let run = finished();
    for text in [" ".to_string(), "x".repeat(5_001)] {
        let models = models(vec![
            json!({ "lines": [{ "id": "x", "text": text, "claims": ["a"] }] }),
        ]);
        let out = write(
            &models,
            Tier::Lite,
            "q",
            &run.claims,
            &run.sources,
            &[],
            &[],
            &[],
        )
        .await;
        assert!(out.is_err(), "{out:?}");
    }
}

#[test]
fn a_blank_title_or_uncited_blank_claim_does_not_stop_publishing() {
    let mut run = finished();
    run.sources[0].title = "  ".into();
    let mut blank = claim("c");
    blank.source_id = "s-a".into();
    blank.text = " ".into();
    blank.review = None;
    run.claims.push(blank);
    let record = Record::in_memory().unwrap();
    let report = record.get(&publish(&run, &record).unwrap()).unwrap();
    assert_eq!(report.sources[0].title, "Untitled");
    assert_eq!(report.claims.len(), 2);
}
