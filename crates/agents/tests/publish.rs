//! The agents' work in the team's claim record, with a fake network.

use std::collections::VecDeque;
use std::sync::Mutex;

use agents::*;
use serde_json::{Value, json};
use server::{Store as Record, Who};
use tekmerion_core::{Notice, State};

struct Fake(Mutex<VecDeque<Value>>);

impl Transport for Fake {
    async fn post(&self, _: &str, _: &[(&str, String)], _: &Value) -> Result<Reply, String> {
        let content = self
            .0
            .lock()
            .unwrap()
            .pop_front()
            .expect("no reply expected");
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

fn claim(id: &str, source: &str) -> Claim {
    Claim {
        id: id.into(),
        text: format!("claim {id}"),
        quote: "q".into(),
        source_id: source.into(),
        review: Some(Review {
            verdict: Verdict::Supported,
            origin: None,
            disputed_by: Vec::new(),
        }),
    }
}

fn line(id: &str, claims: &[&str], rests_on: &[&str]) -> Line {
    let owned = |ids: &[&str]| ids.iter().map(|i| i.to_string()).collect();
    Line {
        id: id.into(),
        text: format!("line {id}"),
        claims: owned(claims),
        rests_on: owned(rests_on),
        ..Line::default()
    }
}

/// Line one rests on source a alone, line two on line one, line three on b.
fn finished() -> Run {
    let mut run = Run::new("r", "Does it help?", vec!["p".into()]);
    run.sources = ["doi-a", "doi-b"]
        .map(|id| Source {
            id: id.into(),
            title: id.into(),
            retracted: false,
        })
        .into();
    run.claims = vec![claim("x", "doi-a"), claim("y", "doi-b")];
    run.lines = vec![
        line("first", &["x"], &[]),
        line("second", &["y"], &["first"]),
        line("third", &["y"], &[]),
    ];
    run.state = agents::State::Done;
    run
}

fn states(record: &Record, report: &str) -> Vec<State> {
    let report = record.get(report).unwrap();
    report.judge().into_iter().map(|s| s.state).collect()
}

#[test]
fn a_published_report_obeys_the_cross_out_rule() {
    let record = Record::in_memory().unwrap();
    let id = publish(&finished(), &record).unwrap();
    assert_eq!(states(&record, &id), [State::Stands; 3]);

    record.cross_out(&id, "s1", true, Who::User).unwrap();
    assert_eq!(
        states(&record, &id),
        [State::Falls, State::CheckAgain, State::Stands]
    );
    let report = record.get(&id).unwrap();
    assert_eq!(report.lines[1].rests_on, ["l1"]);
    assert_eq!(report.sources[0].notice, Notice::NotChecked);
}

#[test]
fn retractions_crossed_out_sources_and_repeats_are_carried_over() {
    let mut run = finished();
    run.sources[0].retracted = true;
    run.crossed_out = vec!["doi-b".into()];
    run.claims[1].review.as_mut().unwrap().disputed_by = vec!["x".into(), "x".into()];
    run.lines[0].claims = vec!["x".into(), "x".into()];
    let record = Record::in_memory().unwrap();
    let report = record.get(&publish(&run, &record).unwrap()).unwrap();
    assert_eq!(report.sources[0].notice, Notice::Retracted);
    assert!(report.sources[1].crossed_out);
    assert_eq!(report.lines[0].claims, ["c1"]);
    assert_eq!(
        report.claims[1].review.as_ref().unwrap().disputed_by,
        ["c1"]
    );
}

#[test]
fn a_citation_that_does_not_exist_leaves_nothing_behind() {
    let mut run = finished();
    run.lines[2].claims = vec!["made-up".into()];
    let record = Record::in_memory().unwrap();
    assert!(publish(&run, &record).is_err());
    assert!(record.list().unwrap().is_empty());
}

#[tokio::test]
async fn a_fallen_line_gets_a_suggestion_and_keeps_its_text() {
    let record = Record::in_memory().unwrap();
    let id = publish(&finished(), &record).unwrap();
    record.cross_out(&id, "s1", true, Who::User).unwrap();

    let models = models(vec![
        json!({ "lines": [{ "id": "l1", "text": "new", "claims": ["c2"] }] }),
    ]);
    let saved = suggest_repairs(&models, Tier::Lite, &record, &id)
        .await
        .unwrap();
    assert_eq!(saved, 1);
    let report = record.get(&id).unwrap();
    assert_eq!(report.lines[0].text, "line first");
    assert_eq!(report.lines[0].suggestion.as_ref().unwrap().text, "new");
    assert!(report.judge()[0].offer_suggestion);
    // Asking again does nothing, and costs no request.
    let again = suggest_repairs(&models, Tier::Lite, &record, &id).await;
    assert_eq!(again.unwrap(), 0);
}

#[tokio::test]
async fn nothing_left_to_write_from_means_no_request() {
    let record = Record::in_memory().unwrap();
    let id = publish(&finished(), &record).unwrap();
    for source in ["s1", "s2"] {
        record.cross_out(&id, source, true, Who::User).unwrap();
    }
    let saved = suggest_repairs(&models(Vec::new()), Tier::Lite, &record, &id).await;
    assert_eq!(saved.unwrap(), 0);
}
