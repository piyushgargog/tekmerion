//! The loop, with fake steps.

use std::collections::VecDeque;
use std::sync::Mutex;

use agents::{
    Claim, Error, Line, Review, Run, Source, Stage, State, Steps, Store, Verdict, advance,
};

/// Each step succeeds unless the next scripted error says otherwise.
#[derive(Default)]
struct Script {
    errors: Mutex<VecDeque<Option<Error>>>,
    seen: Mutex<Vec<(Stage, Vec<String>)>>,
}

impl Script {
    fn with(errors: Vec<Option<Error>>) -> Self {
        Self {
            errors: Mutex::new(errors.into()),
            ..Self::default()
        }
    }
}

impl Steps for Script {
    async fn step(&self, stage: Stage, run: &mut Run) -> Result<(), Error> {
        self.seen.lock().unwrap().push((stage, run.targets.clone()));
        if stage == Stage::Search && run.sources.is_empty() {
            run.sources.push(Source {
                id: "s1".into(),
                ..Source::default()
            });
            run.claims.push(Claim {
                id: "c1".into(),
                source_id: "s1".into(),
                ..Claim::default()
            });
        }
        // Reviews one claim before whatever this step's outcome is.
        if stage == Stage::Check {
            run.claims[0].review = Some(Review {
                verdict: Verdict::Supported,
                origin: None,
                disputed_by: Vec::new(),
            });
        }
        if stage == Stage::Write && run.lines.is_empty() {
            run.lines = ["a", "b"]
                .map(|id| Line {
                    id: id.into(),
                    text: format!("line {id}"),
                    ..Line::default()
                })
                .into();
        }
        match self.errors.lock().unwrap().pop_front().flatten() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

fn approved() -> Run {
    let mut run = Run::new("r1", "q", vec!["part".into()]);
    assert!(run.approve(run.plan.clone()));
    run
}

fn bad() -> Option<Error> {
    Some(Error::BadReply("nothing found".into()))
}

#[tokio::test]
async fn nothing_runs_before_approval() {
    let (mut run, script) = (Run::new("r1", "q", vec!["p".into()]), Script::default());
    advance(&mut run, &script, &Store::in_memory().unwrap())
        .await
        .unwrap();
    assert_eq!(run.state, State::AwaitingApproval);
    assert!(script.seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn only_fallen_lines_go_back_to_search() {
    let (mut run, script) = (approved(), Script::default());
    let store = Store::in_memory().unwrap();
    advance(&mut run, &script, &store).await.unwrap();
    assert_eq!(run.state, State::Done);

    assert!(!run.cross_out("unknown", &["b".to_string()]));
    assert!(run.cross_out("s1", &["b".to_string()]));
    let saved_before = run.crossed_out.clone();
    advance(&mut run, &script, &store).await.unwrap();
    assert_eq!(saved_before, ["s1"]);
    assert_eq!(store.load("r1").unwrap().unwrap().crossed_out, ["s1"]);
    let seen = script.seen.lock().unwrap();
    assert_eq!(seen[4], (Stage::Search, vec!["line b".to_string()]));
    assert!(run.repair.is_empty());
}

#[tokio::test]
async fn two_failures_ask_the_user_and_retry_carries_on() {
    let (mut run, script) = (approved(), Script::with(vec![bad(), bad()]));
    let store = Store::in_memory().unwrap();
    advance(&mut run, &script, &store).await.unwrap();
    assert!(matches!(
        run.state,
        State::AskUser {
            stage: Stage::Search,
            ..
        }
    ));
    assert_eq!(script.seen.lock().unwrap().len(), 2);

    assert!(run.retry());
    advance(&mut run, &script, &store).await.unwrap();
    assert_eq!(run.state, State::Done);
}

#[tokio::test]
async fn a_stopped_run_continues_from_the_saved_stage() {
    let path = std::env::temp_dir().join(format!("tekmerion-{}.db", std::process::id()));
    let limit = Some(Error::LimitReached("daily".into()));
    let mut run = approved();
    let script = Script::with(vec![None, limit]);
    advance(&mut run, &script, &Store::open(&path).unwrap())
        .await
        .unwrap_err();

    let store = Store::open(&path).unwrap();
    let mut loaded = store.load("r1").unwrap().unwrap();
    assert_eq!(loaded.state, State::Working(Stage::Check));
    assert_eq!(loaded.tries, 0);
    // The review finished before the limit was saved.
    assert!(loaded.claims[0].review.is_some());
    let script = Script::default();
    advance(&mut loaded, &script, &store).await.unwrap();
    assert_eq!(script.seen.lock().unwrap()[0].0, Stage::Check);
    assert_eq!(loaded.state, State::Done);
    drop(store);
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn a_second_cross_out_during_a_repair_keeps_both_lines() {
    let (mut run, script) = (approved(), Script::default());
    let store = Store::in_memory().unwrap();
    advance(&mut run, &script, &store).await.unwrap();
    assert!(run.cross_out("s1", &["a".to_string()]));
    assert!(run.cross_out("s1", &["b".to_string()]));
    assert_eq!(run.repair, ["a", "b"]);
    assert_eq!(run.targets, ["line a", "line b"]);
}

#[tokio::test]
async fn the_user_can_search_again_from_a_dead_end() {
    let (mut run, script) = (approved(), Script::with(vec![None, None, bad(), bad()]));
    let store = Store::in_memory().unwrap();
    advance(&mut run, &script, &store).await.unwrap();
    assert!(matches!(
        run.state,
        State::AskUser {
            stage: Stage::Write,
            ..
        }
    ));
    assert!(run.search_again());
    assert_eq!(run.state, State::Working(Stage::Search));
}

#[tokio::test]
async fn dropping_the_stuck_line_finishes_the_run() {
    let (mut run, script) = (approved(), Script::default());
    let store = Store::in_memory().unwrap();
    advance(&mut run, &script, &store).await.unwrap();
    assert!(run.cross_out("s1", &["a".to_string()]));
    *script.errors.lock().unwrap() = [bad(), bad()].into();
    advance(&mut run, &script, &store).await.unwrap();
    assert!(matches!(run.state, State::AskUser { .. }));
    assert!(run.drop_line("a"));
    assert_eq!(run.state, State::Done);
    assert!(run.repair.is_empty());
}

#[test]
fn dropping_a_line_marks_the_lines_that_rested_on_it() {
    let line = |id: &str, rests_on: &[&str]| Line {
        id: id.into(),
        rests_on: rests_on.iter().map(|l| l.to_string()).collect(),
        ..Line::default()
    };
    let mut run = Run::new("r1", "q", vec!["p".into()]);
    // c rests on b, which rests on a. d stands on its own.
    run.lines = vec![
        line("a", &[]),
        line("b", &["a"]),
        line("c", &["b"]),
        line("d", &[]),
    ];
    run.state = State::Done;
    assert!(run.drop_line("a"));
    let marked: Vec<(&str, bool)> = run
        .lines
        .iter()
        .map(|l| (l.id.as_str(), l.check_again))
        .collect();
    assert_eq!(
        marked,
        [("a", false), ("b", true), ("c", true), ("d", false)]
    );
}
