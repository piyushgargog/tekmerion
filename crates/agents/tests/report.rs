//! Writer, Analyst and the whole team, with a fake network and search.

use std::collections::VecDeque;
use std::sync::Mutex;

use agents::*;
use serde_json::{Value, json};

/// Replies in order: a Groq answer for `/chat/`, otherwise a Gemini one.
struct Fake(Mutex<VecDeque<Value>>);

impl Transport for Fake {
    async fn post(&self, url: &str, _: &[(&str, String)], _: &Value) -> Result<Reply, String> {
        let content = self.0.lock().unwrap().pop_front().expect("a reply");
        let body = if url.contains("/chat/") {
            json!({ "choices": [{ "message": { "content": content.to_string() } }] })
        } else {
            json!({ "status": "completed", "steps": [{ "type": "model_output",
                    "content": [{ "type": "text", "text": content.to_string() }] }] })
        };
        Ok(Reply {
            status: 200,
            retry_after: None,
            body,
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

fn claim(id: &str, verdict: Verdict) -> Claim {
    Claim {
        id: id.into(),
        text: format!("claim {id}"),
        quote: "q".into(),
        source_id: format!("s-{id}"),
        review: Some(Review {
            verdict,
            origin: None,
            disputed_by: Vec::new(),
        }),
    }
}

fn line(id: &str, claims: &[&str]) -> Line {
    Line {
        id: id.into(),
        text: format!("line {id}"),
        claims: claims.iter().map(|c| c.to_string()).collect(),
        ..Line::default()
    }
}

#[tokio::test]
async fn writer_rejects_citations_that_are_not_usable() {
    let claims = [
        claim("a", Verdict::Supported),
        claim("b", Verdict::NotSupported),
    ];
    for bad in ["b", "made-up"] {
        let models = models(vec![
            json!({ "lines": [{ "id": "x", "text": "t", "claims": [bad] }] }),
        ]);
        let error = write(&models, Tier::Lite, "q", &claims, &[], &[], &[], &[])
            .await
            .unwrap_err();
        assert!(error.to_string().contains("not in the record"));
    }
}

#[test]
fn retracted_sources_are_not_used() {
    let claims = [claim("a", Verdict::Supported)];
    let sources = [Source {
        id: "s-a".into(),
        retracted: true,
        ..Source::default()
    }];
    assert!(usable(&claims, &sources, &[]).is_empty());
}

#[tokio::test]
async fn repair_changes_only_the_fallen_line() {
    let claims = [claim("a", Verdict::Supported)];
    let old = [line("l1", &["old"]), line("l2", &["a"])];
    let models = models(vec![
        json!({ "lines": [{ "id": "l1", "text": "new", "claims": ["a"] }] }),
    ]);
    let new = write(
        &models,
        Tier::Lite,
        "q",
        &claims,
        &[],
        &[],
        &old,
        &["l1".into()],
    )
    .await
    .unwrap();
    assert_eq!(new[0].text, "new");
    assert_eq!(new[1], old[1]);
}

#[tokio::test]
async fn analyst_links_only_to_earlier_lines_and_keeps_user_links() {
    let claims = [claim("a", Verdict::Supported)];
    let mut lines = [line("l1", &["a"]), line("l2", &["a"]), line("l3", &["a"])];
    correct(
        &mut lines,
        &claims,
        &[],
        &[],
        "l3",
        vec!["a".into()],
        vec!["l1".into()],
    )
    .unwrap();
    assert!(
        correct(
            &mut lines,
            &claims,
            &[],
            &[],
            "l1",
            vec!["zz".into()],
            vec![]
        )
        .is_err()
    );

    let models = models(vec![json!({ "links": [
        { "id": "l1", "rests_on": ["l2"] },
        { "id": "l2", "rests_on": ["l1", "l2", "nope"] },
        { "id": "l3", "rests_on": [] },
    ] })]);
    link(&models, &mut lines).await.unwrap();
    assert!(lines[0].rests_on.is_empty());
    assert_eq!(lines[1].rests_on, ["l1"]);
    assert_eq!(lines[2].rests_on, ["l1"]);
    assert_eq!(sources_of(&lines[0], &claims), ["s-a".to_string()].into());
}

#[test]
fn score_compares_with_marked_links() {
    let ours = [line("l1", &["a", "b"])];
    let marked = [line("l1", &["a"]), line("l2", &["c"])];
    let score = score(&ours, &marked).unwrap();
    assert_eq!((score.precision, score.recall), (0.5, 0.5));
}

struct OneClaim;

impl Search for OneClaim {
    async fn find(&self, _: &[String]) -> Result<(Vec<Source>, Vec<Claim>), Error> {
        let mut found = claim("a", Verdict::Supported);
        found.review = None;
        Ok((Vec::new(), vec![found]))
    }
}

#[tokio::test]
async fn the_team_takes_a_run_from_plan_to_report() {
    let team = Team {
        models: models(vec![
            json!({ "answers": [{ "n": 0, "answer": { "verdict": "supported" } }] }),
            json!({ "lines": [{ "id": "x", "text": "t", "claims": ["a"] }] }),
        ])
        .into(),
        search: OneClaim,
        writer: Tier::Lite,
    };
    let mut run = Run::new("r", "q", vec!["p".into()]);
    run.approve(run.plan.clone());
    advance(&mut run, &team, &Store::in_memory().unwrap())
        .await
        .unwrap();
    assert_eq!(run.state, State::Done);
    assert_eq!(run.lines[0].id, "l1");
}

#[test]
fn a_user_link_needs_a_usable_claim() {
    let claims = [
        claim("a", Verdict::Supported),
        claim("b", Verdict::NotSupported),
    ];
    let mut lines = [line("l1", &["a"])];
    let crossed = ["s-a".to_string()];
    for (ids, crossed) in [
        (vec![], &[][..]),
        (vec!["b"], &[][..]),
        (vec!["a"], &crossed[..]),
    ] {
        let ids = ids.into_iter().map(String::from).collect();
        assert!(correct(&mut lines, &claims, &[], crossed, "l1", ids, vec![]).is_err());
    }
    assert_eq!(lines[0], line("l1", &["a"]));
}

struct NothingNew;

impl Search for NothingNew {
    async fn find(&self, _: &[String]) -> Result<(Vec<Source>, Vec<Claim>), Error> {
        Ok((Vec::new(), Vec::new()))
    }
}

#[tokio::test]
async fn a_saved_claim_repairs_a_crossed_out_line() {
    let team = Team {
        models: models(vec![
            json!({ "lines": [{ "id": "l1", "text": "new", "claims": ["b"] }] }),
        ])
        .into(),
        search: NothingNew,
        writer: Tier::Lite,
    };
    let mut run = Run::new("r", "q", vec!["p".into()]);
    run.claims = vec![
        claim("a", Verdict::Supported),
        claim("b", Verdict::Supported),
    ];
    run.lines = vec![line("l1", &["a"])];
    run.state = State::Done;
    assert!(run.cross_out("s-a", &["l1".to_string()]));
    advance(&mut run, &team, &Store::in_memory().unwrap())
        .await
        .unwrap();
    assert_eq!(run.state, State::Done);
    assert_eq!(run.lines[0].claims, ["b"]);
}

struct NowRetracted;

impl Search for NowRetracted {
    async fn find(&self, _: &[String]) -> Result<(Vec<Source>, Vec<Claim>), Error> {
        let source = Source {
            id: "s-a".into(),
            retracted: true,
            ..Source::default()
        };
        Ok((vec![source], Vec::new()))
    }
}

#[tokio::test]
async fn a_source_found_retracted_gets_its_lines_repaired() {
    // Nothing is about l1 any more, so it is marked instead of rewritten.
    let team = Team {
        models: models(vec![
            json!({ "lines": [
                { "id": "l1", "text": "", "claims": [] },
                { "id": "l2", "text": "new", "claims": ["b"] },
            ] }),
            json!({ "links": [] }),
        ])
        .into(),
        search: NowRetracted,
        writer: Tier::Lite,
    };
    let mut run = Run::new("r", "q", vec!["p".into()]);
    run.claims = ["a", "b", "c"]
        .map(|id| claim(id, Verdict::Supported))
        .into();
    run.lines = vec![line("l1", &["a"]), line("l2", &["c"])];
    run.state = State::Done;
    assert!(run.cross_out("s-c", &["l2".to_string()]));
    advance(&mut run, &team, &Store::in_memory().unwrap())
        .await
        .unwrap();
    assert_eq!(run.state, State::Done);
    assert!(run.lines[0].unbacked && run.lines[0].claims.is_empty());
    assert_eq!(run.lines[1].claims, ["b"]);
    assert!(run.drop_line("l1"));
    assert!(run.lines[0].dropped && !run.lines[1].dropped);
    assert!(!run.drop_line("l1"));
}

#[tokio::test]
async fn a_first_report_still_needs_a_citation_on_every_line() {
    let claims = [claim("a", Verdict::Supported)];
    let models = models(vec![
        json!({ "lines": [{ "id": "x", "text": "t", "claims": [] }] }),
    ]);
    let result = write(&models, Tier::Lite, "q", &claims, &[], &[], &[], &[]).await;
    assert!(result.is_err());
}

#[tokio::test]
async fn a_line_with_another_source_left_is_not_rewritten() {
    // Nothing is queued for l1, so only l2 may be rewritten.
    let team = Team {
        models: models(vec![
            json!({ "lines": [{ "id": "l2", "text": "new", "claims": ["b"] }] }),
            json!({ "links": [] }),
        ])
        .into(),
        search: NothingNew,
        writer: Tier::Lite,
    };
    let mut run = Run::new("r", "q", vec!["p".into()]);
    run.claims = vec![
        claim("a", Verdict::Supported),
        claim("b", Verdict::Supported),
    ];
    run.lines = vec![line("l1", &["a", "b"]), line("l2", &["a"])];
    run.state = State::Done;
    assert!(run.cross_out("s-a", &["l2".to_string()]));
    advance(&mut run, &team, &Store::in_memory().unwrap())
        .await
        .unwrap();
    assert_eq!(run.state, State::Done);
    assert_eq!(run.lines[0], line("l1", &["a", "b"]));
    assert_eq!(run.lines[1].claims, ["b"]);
}

#[tokio::test]
async fn linking_again_keeps_the_link_to_a_dropped_line() {
    // The model says nothing rests on anything, and is not asked about l1.
    let models = models(vec![json!({ "links": [] })]);
    let mut lines = [line("l1", &["a"]), line("l2", &["a"]), line("l3", &["a"])];
    lines[0].dropped = true;
    lines[1].rests_on = vec!["l1".into()];
    link(&models, &mut lines).await.unwrap();
    assert_eq!(lines[1].rests_on, ["l1"]);
    assert!(lines[2].rests_on.is_empty());
}
