//! The API on a database in memory. No network.

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use server::{SavedRun, Store, Who};
use tekmerion_core::{
    Kind, Links, NewClaim, NewLine, NewSource, Notice, Report, Review, Suggestion, Verdict,
};
use tower::ServiceExt;

const EXAMPLE: &str = include_str!("../../core/example-report.json");

/// The API with someone signed in.
#[derive(Clone)]
struct Client {
    router: Router,
    cookie: String,
}

async fn app(store: Store) -> Client {
    let router = server::app(store, false);
    let me = json!({ "email": "me@example.com", "password": "a long password" });
    let request = Request::post("/api/account")
        .header("content-type", "application/json")
        .body(Body::from(me.to_string()))
        .unwrap();
    let reply = router.clone().oneshot(request).await.unwrap();
    let cookie = reply.headers()["set-cookie"].to_str().unwrap();
    let cookie = cookie.split(';').next().unwrap().to_string();
    Client { router, cookie }
}

async fn send(app: &Client, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json")
        .header("cookie", &app.cookie)
        .body(Body::from(body.to_string()))
        .unwrap();
    let reply = app.router.clone().oneshot(request).await.unwrap();
    let status = reply.status();
    let bytes = reply.into_body().collect().await.unwrap().to_bytes();
    let body = serde_json::from_slice(&bytes)
        .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into()));
    (status, body)
}

async fn ok(app: &Client, method: &str, path: &str, body: Value) -> Value {
    let (status, reply) = send(app, method, path, body).await;
    assert!(status.is_success(), "{method} {path}: {status} {reply}");
    reply
}

/// A report with two sources, two checked claims and two lines. Returns its
/// path.
async fn small(app: &Client) -> String {
    let new = json!({ "kind": "draft", "title": "My draft" });
    let report = ok(app, "POST", "/api/reports", new).await;
    let at = format!("/api/reports/{}", report["id"].as_str().unwrap());
    for title in ["One", "Two"] {
        ok(
            app,
            "POST",
            &format!("{at}/sources"),
            json!({ "title": title }),
        )
        .await;
    }
    for source in ["s1", "s2"] {
        let claim = json!({ "source_id": source, "text": "t", "quote": "q" });
        let made = ok(app, "POST", &format!("{at}/claims"), claim).await;
        let review = format!("{at}/claims/{}/review", made["id"].as_str().unwrap());
        ok(app, "PUT", &review, json!({ "verdict": "supported" })).await;
    }
    let line = json!({ "text": "A.", "claims": ["c1", "c2"] });
    ok(app, "POST", &format!("{at}/lines"), line).await;
    let line = json!({ "text": "So B.", "rests_on": ["l1"] });
    ok(app, "POST", &format!("{at}/lines"), line).await;
    at
}

/// Builds the example report through the API. Returns its path.
async fn build_example(app: &Client) -> String {
    let example: Value = serde_json::from_str(EXAMPLE).unwrap();
    let list = |key: &str| example[key].as_array().unwrap().clone();
    let pick = |item: &Value, keys: &[&str]| -> Value {
        keys.iter()
            .map(|k| (k.to_string(), item[*k].clone()))
            .collect()
    };

    let report = ok(
        app,
        "POST",
        "/api/reports",
        pick(&example, &["kind", "title"]),
    )
    .await;
    let at = format!("/api/reports/{}", report["id"].as_str().unwrap());
    for s in list("sources") {
        let new = pick(&s, &["title", "authors", "year", "doi", "url"]);
        ok(app, "POST", &format!("{at}/sources"), new).await;
    }
    for s in list("sources") {
        let one = format!("{at}/sources/{}", s["id"].as_str().unwrap());
        let notice = json!({ "notice": s["notice"], "date": s["notice_date"] });
        ok(app, "PUT", &format!("{one}/notice"), notice).await;
        ok(
            app,
            "PUT",
            &format!("{one}/includes"),
            pick(&s, &["includes"]),
        )
        .await;
        ok(
            app,
            "PUT",
            &format!("{one}/crossed-out"),
            pick(&s, &["crossed_out"]),
        )
        .await;
    }
    for c in list("claims") {
        let new = pick(&c, &["source_id", "text", "quote"]);
        let made = ok(app, "POST", &format!("{at}/claims"), new).await;
        let review = format!("{at}/claims/{}/review", made["id"].as_str().unwrap());
        if !c["review"].is_null() {
            ok(app, "PUT", &review, c["review"].clone()).await;
        }
    }
    for l in list("lines") {
        let new = pick(&l, &["text", "claims", "rests_on"]);
        let made = ok(app, "POST", &format!("{at}/lines"), new).await;
        let suggestion = format!("{at}/lines/{}/suggestion", made["id"].as_str().unwrap());
        ok(app, "PUT", &suggestion, pick(&l, &["suggestion"])).await;
    }
    at
}

#[tokio::test]
async fn the_example_can_be_built_through_the_api() {
    let app = app(Store::in_memory().unwrap()).await;
    let at = build_example(&app).await;
    let example: Value = serde_json::from_str(EXAMPLE).unwrap();
    let list = |key: &str| example[key].as_array().unwrap().clone();

    // Ids and times differ, and what comes in over HTTP counts as the user's.
    let mut built = ok(&app, "GET", &at, Value::Null).await;
    built["id"] = example["id"].clone();
    built["created_at"] = example["created_at"].clone();
    for (n, claim) in list("claims").iter().enumerate() {
        built["claims"][n]["found_at"] = claim["found_at"].clone();
    }
    for (n, line) in list("lines").iter().enumerate() {
        built["lines"][n]["linked_by"] = line["linked_by"].clone();
    }
    assert_eq!(built, example);
}

#[tokio::test]
async fn crossing_out_a_source_is_saved_and_can_be_undone() {
    let app = app(Store::in_memory().unwrap()).await;
    let at = small(&app).await;
    let path = format!("{at}/sources/s1/crossed-out");
    for on in [true, false] {
        ok(&app, "PUT", &path, json!({ "crossed_out": on })).await;
        let report = ok(&app, "GET", &at, Value::Null).await;
        assert_eq!(report["sources"][0]["crossed_out"], on);
        assert_eq!(report["sources"][1]["crossed_out"], false);
    }
    let log = ok(&app, "GET", &format!("{at}/log"), Value::Null).await;
    let last: Vec<&str> = log
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .take(2)
        .map(|e| e["action"].as_str().unwrap())
        .collect();
    assert_eq!(last, ["put_back", "crossed_out"]);
}

#[tokio::test]
async fn bad_requests_change_nothing() {
    let app = app(Store::in_memory().unwrap()).await;
    let at = small(&app).await;
    let before = ok(&app, "GET", &at, Value::Null).await;
    let log = ok(&app, "GET", &format!("{at}/log"), Value::Null).await;

    let bad = [
        (
            "POST",
            "/claims",
            json!({ "source_id": "s9", "text": "t" }),
            400,
        ),
        (
            "POST",
            "/lines",
            json!({ "text": "x", "claims": ["c9"] }),
            400,
        ),
        (
            "POST",
            "/lines",
            json!({ "text": "x", "claims": ["c1", "c1"] }),
            400,
        ),
        ("POST", "/lines", json!({ "text": "  " }), 400),
        (
            "POST",
            "/sources",
            json!({ "title": "x", "url": "javascript:alert(1)" }),
            400,
        ),
        (
            "POST",
            "/sources",
            json!({ "title": "x", "doi": "hello" }),
            400,
        ),
        (
            "POST",
            "/sources",
            json!({ "title": "x", "tittle": "y" }),
            400,
        ),
        (
            "PUT",
            "/sources/s1/includes",
            json!({ "includes": ["s1"] }),
            400,
        ),
        (
            "PUT",
            "/sources/s9/crossed-out",
            json!({ "crossed_out": true }),
            404,
        ),
        (
            "POST",
            "/sources",
            json!({ "title": "x", "url": "https://" }),
            400,
        ),
        (
            "POST",
            "/sources",
            json!({ "title": "x", "url": format!("https://x.org/{}", "a".repeat(3000)) }),
            400,
        ),
        (
            "POST",
            "/sources",
            json!({ "title": "x", "authors": [""] }),
            400,
        ),
        ("POST", "/sources", json!({ "title": "x", "year": -5 }), 400),
        (
            "POST",
            "/sources",
            json!({ "title": "x", "doi": "10./" }),
            400,
        ),
        (
            "PUT",
            "/sources/s1/notice",
            json!({ "notice": "retracted", "date": "x".repeat(50) }),
            400,
        ),
        // A line may rest only on an earlier one.
        (
            "PUT",
            "/lines/l1/links",
            json!({ "claims": [], "rests_on": ["l2"] }),
            400,
        ),
        (
            "PUT",
            "/lines/l1/links",
            json!({ "claims": [], "rests_on": ["l1"] }),
            400,
        ),
        (
            "PUT",
            "/claims/c1/review",
            json!({ "verdict": "supported", "disputed_by": ["c1"] }),
            400,
        ),
        (
            "PUT",
            "/claims/c1/review",
            json!({ "verdict": "probably" }),
            400,
        ),
        (
            "PUT",
            "/lines/l1/suggestion",
            json!({ "suggestion": { "text": "x", "claims": [] } }),
            400,
        ),
    ];
    for (method, path, body, expected) in bad {
        let (status, reply) = send(&app, method, &format!("{at}{path}"), body.clone()).await;
        assert_eq!(status, expected, "{method} {path} {body}: {reply}");
        assert!(reply["error"].is_string(), "{path}: {reply}");
    }
    let (status, _) = send(&app, "GET", "/api/reports/nope", Value::Null).await;
    assert_eq!(status, 404);

    assert_eq!(ok(&app, "GET", &at, Value::Null).await, before);
    assert_eq!(
        ok(&app, "GET", &format!("{at}/log"), Value::Null).await,
        log
    );
}

#[tokio::test]
async fn a_claim_with_no_quote_is_never_supported() {
    let app = app(Store::in_memory().unwrap()).await;
    let at = small(&app).await;
    let claim = json!({ "source_id": "s1", "text": "t" });
    let made = ok(&app, "POST", &format!("{at}/claims"), claim).await;
    let path = format!("{at}/claims/{}/review", made["id"].as_str().unwrap());
    let (status, _) = send(&app, "PUT", &path, json!({ "verdict": "supported" })).await;
    assert_eq!(status, 400);
    ok(&app, "PUT", &path, json!({ "verdict": "could_not_open" })).await;
}

#[test]
fn an_agent_cannot_overwrite_a_link_the_user_set() {
    let store = Store::in_memory().unwrap();
    let agent = Who::Agent("Analyst");
    let id = store.create(Kind::Question, "q", Who::User).unwrap().id;
    let source = NewSource {
        title: "One".into(),
        ..NewSource::default()
    };
    store.add_source(&id, source, agent).unwrap();
    let claim = NewClaim {
        source_id: "s1".into(),
        text: "t".into(),
        quote: "q".into(),
    };
    store.add_claim(&id, claim, agent).unwrap();
    let line = NewLine {
        text: "x".into(),
        claims: vec!["c1".into()],
        ..NewLine::default()
    };
    store.add_line(&id, line, agent).unwrap();

    store.set_links(&id, "l1", Links::default(), agent).unwrap();
    store
        .set_links(&id, "l1", Links::default(), Who::User)
        .unwrap();
    assert!(store.set_links(&id, "l1", Links::default(), agent).is_err());
    let who: Vec<String> = store.log(&id).unwrap().into_iter().map(|e| e.who).collect();
    assert_eq!(
        who,
        ["user", "Analyst", "Analyst", "Analyst", "Analyst", "user"]
    );
}

#[test]
fn reports_survive_a_restart_and_the_log_cannot_be_changed() {
    let path = std::env::temp_dir().join(format!("tekmerion-server-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let store = Store::open(&path).unwrap();
    let made: Report = store.create(Kind::Draft, "Kept", Who::User).unwrap();
    drop(store);

    let store = Store::open(&path).unwrap();
    assert_eq!(store.get(&made.id).unwrap(), made);
    assert_eq!(store.list().unwrap()[0].title, "Kept");
    drop(store);

    let db = rusqlite::Connection::open(&path).unwrap();
    assert!(db.execute("UPDATE log SET who = 'x'", []).is_err());
    assert!(db.execute("DELETE FROM log", []).is_err());
    // A file from a newer version is refused, not damaged.
    db.pragma_update(None, "user_version", 99).unwrap();
    drop(db);
    assert!(Store::open(&path).is_err());
    let _ = std::fs::remove_file(path);
}

#[test]
fn many_writers_at_once_lose_nothing() {
    let store = Store::in_memory().unwrap();
    let id = store.create(Kind::Question, "q", Who::User).unwrap().id;
    std::thread::scope(|scope| {
        for t in 0..8 {
            let (store, id) = (store.clone(), &id);
            scope.spawn(move || {
                for n in 0..25 {
                    let source = NewSource {
                        title: format!("{t}-{n}"),
                        ..NewSource::default()
                    };
                    store
                        .add_source(id, source, Who::Agent("Discovery"))
                        .unwrap();
                }
            });
        }
    });
    let report = store.get(&id).unwrap();
    let ids: std::collections::HashSet<_> = report.sources.iter().map(|s| &s.id).collect();
    assert_eq!(ids.len(), 200);
}

#[tokio::test]
async fn hindi_text_comes_back_unchanged() {
    let app = app(Store::in_memory().unwrap()).await;
    let title = "क्या AI से पढ़ाई बेहतर होती है? “हाँ” 🙂";
    let new = json!({ "kind": "question", "title": title });
    let made = ok(&app, "POST", "/api/reports", new).await;
    let path = format!("/api/reports/{}", made["id"].as_str().unwrap());
    assert_eq!(ok(&app, "GET", &path, Value::Null).await["title"], title);
}

#[tokio::test]
async fn standing_follows_what_is_saved() {
    let app = app(Store::in_memory().unwrap()).await;
    let at = small(&app).await;
    let states = async || -> Vec<Value> {
        let now = ok(&app, "GET", &format!("{at}/standing"), Value::Null).await;
        now.as_array()
            .unwrap()
            .iter()
            .map(|s| s["state"].clone())
            .collect()
    };
    assert_eq!(states().await, ["stands", "stands"]);
    for source in ["s1", "s2"] {
        let path = format!("{at}/sources/{source}/crossed-out");
        ok(&app, "PUT", &path, json!({ "crossed_out": true })).await;
    }
    assert_eq!(states().await, ["falls", "check_again"]);
    let path = format!("{at}/lines/l1/dropped");
    ok(&app, "PUT", &path, json!({ "dropped": true })).await;
    assert_eq!(states().await, ["dropped", "check_again"]);
}

#[test]
fn a_file_from_before_lines_could_be_dropped_still_opens() {
    let path = std::env::temp_dir().join(format!("tekmerion-old-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(include_str!("../src/schema.sql")).unwrap();
    db.execute_batch(
        "PRAGMA user_version = 1;
         INSERT INTO reports VALUES ('r', 'draft', 'Old', 'then');
         INSERT INTO lines VALUES ('r', 'l1', 'A line.', 'user', NULL);",
    )
    .unwrap();
    drop(db);
    for _ in 0..2 {
        let store = Store::open(&path).unwrap();
        let line = store.get("r").unwrap().lines.remove(0);
        assert_eq!((line.text.as_str(), line.dropped), ("A line.", false));
    }
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn a_saved_run_opens_on_another_computer_and_replays() {
    let here = app(Store::in_memory().unwrap()).await;
    let at = build_example(&here).await;
    let cross = format!("{at}/sources/s1/crossed-out");
    ok(&here, "PUT", &cross, json!({ "crossed_out": true })).await;
    let file = ok(&here, "GET", &format!("{at}/saved-run"), Value::Null).await;

    let there = app(Store::in_memory().unwrap()).await;
    small(&there).await; // so row numbers differ
    let opened = ok(&there, "POST", "/api/saved-runs", file.clone()).await;
    assert_eq!(opened["saved_run"], file["saved_at"]);
    let copy = format!("/api/reports/{}", opened["id"].as_str().unwrap());
    let report = ok(&there, "GET", &copy, Value::Null).await;
    assert_eq!(report, opened);
    for part in ["sources", "claims", "lines"] {
        assert_eq!(report[part], file["report"][part]);
    }
    let standing = |app: Client, at: String| async move {
        ok(&app, "GET", &format!("{at}/standing"), Value::Null).await
    };
    assert_eq!(
        standing(there.clone(), copy.clone()).await,
        standing(here, at).await
    );

    // Before the last change of the run, the source was not crossed out.
    let log = ok(&there, "GET", &format!("{copy}/log"), Value::Null).await;
    let log = log.as_array().unwrap();
    assert_eq!(log.len(), file["log"].as_array().unwrap().len() + 1);
    let n = |back: usize| log[log.len() - back]["n"].as_i64().unwrap();
    for (back, crossed_out) in [(1, true), (2, true), (3, false)] {
        let path = format!("{copy}?at={}", n(back));
        let then = ok(&there, "GET", &path, Value::Null).await;
        assert_eq!(
            then["sources"][0]["crossed_out"], crossed_out,
            "{back} back"
        );
    }
    let first = ok(
        &there,
        "GET",
        &format!("{copy}?at={}", log[0]["n"]),
        Value::Null,
    )
    .await;
    assert_eq!(first["sources"], json!([]));
    // A replay never looks like a live run, or like another report.
    assert_eq!(first["saved_run"], file["saved_at"]);
    assert_eq!(first["id"], opened["id"]);
    for wrong in ["99999999", "-1"] {
        let path = format!("{copy}?at={wrong}");
        assert_eq!(send(&there, "GET", &path, Value::Null).await.0, 404);
    }
    let (status, reply) = send(&there, "GET", &format!("{copy}?at=abc"), Value::Null).await;
    assert_eq!(status, 400);
    assert!(reply["error"].is_string(), "{reply}");
    assert_eq!(
        send(&there, "GET", &format!("{copy}?at=1"), Value::Null)
            .await
            .0,
        404
    );

    // It works like any other report, and can be saved again.
    let cross = format!("{copy}/sources/s2/crossed-out");
    ok(&there, "PUT", &cross, json!({ "crossed_out": true })).await;
    let again = ok(&there, "GET", &format!("{copy}/saved-run"), Value::Null).await;
    ok(&there, "POST", "/api/saved-runs", again).await;
}

#[tokio::test]
async fn a_changed_file_is_refused_and_leaves_nothing_behind() {
    let app = app(Store::in_memory().unwrap()).await;
    let at = small(&app).await;
    let file = ok(&app, "GET", &format!("{at}/saved-run"), Value::Null).await;
    let last = file["log"].as_array().unwrap().len() - 1;

    let mut bad = vec![];
    let mut text = file.clone();
    text["report"]["lines"][0]["text"] = json!("Something else.");
    bad.push(text);
    let mut version = file.clone();
    version["version"] = json!(2);
    bad.push(version);
    let mut empty = file.clone();
    empty["log"] = json!([]);
    bad.push(empty);
    // These change the log to match, so only the rules can stop them.
    let mut url = file.clone();
    url["report"]["sources"][0]["url"] = json!("javascript:alert(1)");
    url["log"][1]["detail"]["url"] = json!("javascript:alert(1)");
    bad.push(url);
    let mut circle = file.clone();
    circle["report"]["lines"][1]["rests_on"] = json!(["l2"]);
    circle["log"][last]["detail"]["rests_on"] = json!(["l2"]);
    bad.push(circle);

    for file in bad {
        let (status, reply) = send(&app, "POST", "/api/saved-runs", file).await;
        assert_eq!(status, 400, "{reply}");
    }
    let all = ok(&app, "GET", "/api/reports", Value::Null).await;
    assert_eq!(all.as_array().unwrap().len(), 1);
}

#[test]
fn a_step_that_changes_nothing_is_kept_in_the_run() {
    let store = Store::in_memory().unwrap();
    let id = store.create(Kind::Question, "q", Who::User).unwrap().id;
    store
        .note(&id, Who::Agent("Discovery"), "Searched arXiv: 0 papers")
        .unwrap();
    let run: SavedRun = store.save_run(&id).unwrap();
    assert_eq!(run.log[1].who, "Discovery");
    let opened = store.open_run(&run, Who::User).unwrap();
    assert_eq!(
        store.log(&opened.id).unwrap()[1].detail,
        "Searched arXiv: 0 papers"
    );
    assert!(store.note("nope", Who::User, "x").is_err());
}

/// Every action once, so every kind of row is in the log.
fn full_run() -> SavedRun {
    let store = Store::in_memory().unwrap();
    let (user, agent) = (Who::User, Who::Agent("Analyst"));
    let id = store.create(Kind::Question, "q", user).unwrap().id;
    for n in 1..=2 {
        let source = NewSource {
            title: format!("Paper {n}"),
            authors: vec!["A. Author".into()],
            year: Some(2020),
            doi: Some(format!("10.1000/{n}")),
            url: Some(format!("https://example.org/{n}")),
        };
        store.add_source(&id, source, agent).unwrap();
        let claim = NewClaim {
            source_id: format!("s{n}"),
            text: "t".into(),
            quote: "q".into(),
        };
        store.add_claim(&id, claim, agent).unwrap();
    }
    let date = Some("2024-01-01".to_string());
    store
        .set_notice(&id, "s1", Notice::Corrected, date, agent)
        .unwrap();
    store
        .set_includes(&id, "s2", vec!["s1".into()], agent)
        .unwrap();
    let review = Review {
        verdict: Verdict::Supported,
        origin: Some("s1".into()),
        disputed_by: vec!["c1".into()],
    };
    store.set_review(&id, "c2", review, agent).unwrap();
    for rests_on in [vec![], vec!["l1".to_string()]] {
        let line = NewLine {
            text: "x".into(),
            claims: vec!["c1".into()],
            rests_on,
        };
        store.add_line(&id, line, agent).unwrap();
    }
    let links = Links {
        claims: vec!["c2".into()],
        rests_on: vec!["l1".into()],
    };
    store.set_links(&id, "l2", links, user).unwrap();
    let new = Suggestion {
        text: "y".into(),
        claims: vec!["c2".into()],
    };
    store.suggest(&id, "l1", Some(new), agent).unwrap();
    for on in [true, false] {
        store.cross_out(&id, "s1", on, user).unwrap();
        store.drop_line(&id, "l1", on, user).unwrap();
    }
    store.note(&id, agent, "Searched arXiv: 0 papers").unwrap();
    store.save_run(&id).unwrap()
}

/// The place of every single value in `v`, and of every list.
fn places(v: &Value, at: String, out: &mut Vec<String>) {
    match v {
        Value::Object(o) => {
            for (key, inner) in o {
                places(inner, format!("{at}/{key}"), out);
            }
        }
        Value::Array(list) => {
            out.push(at.clone());
            for (n, inner) in list.iter().enumerate() {
                places(inner, format!("{at}/{n}"), out);
            }
        }
        _ => out.push(at),
    }
}

#[test]
fn a_file_with_any_one_value_changed_is_refused() {
    let store = Store::in_memory().unwrap();
    // Opened and saved once more, so that row is in the log too.
    let first = store.open_run(&full_run(), Who::User).unwrap();
    let run = store.save_run(&first.id).unwrap();
    store.open_run(&run, Who::User).unwrap();

    let file = serde_json::to_value(&run).unwrap();
    let mut all = Vec::new();
    places(&file, String::new(), &mut all);
    let mut opened = Vec::new();
    for place in all {
        let mut bad = file.clone();
        let value = bad.pointer_mut(&place).unwrap();
        *value = match &*value {
            Value::Null => json!("x"),
            Value::Bool(b) => json!(!b),
            Value::Number(n) => json!(n.as_i64().unwrap() + 1000),
            Value::String(s) => json!(format!("{s}x")),
            Value::Array(list) if list.is_empty() => json!(["x"]),
            _ => json!([]),
        };
        // A file that is not even the right shape is refused before this.
        if let Ok(bad) = serde_json::from_value::<SavedRun>(bad)
            && store.open_run(&bad, Who::User).is_ok()
        {
            opened.push(place);
        }
    }
    // A name, and the words of a note, are only what the file says. Nothing in
    // it could show that they were changed.
    let step = run.log.iter().position(|e| e.action == "step").unwrap();
    opened.retain(|p| !p.ends_with("/who") && *p != format!("/log/{step}/detail"));
    // The last row's number can go up without breaking the order.
    opened.retain(|p| *p != format!("/log/{}/n", run.log.len() - 1));
    // The first links of l2 are replaced as a whole later on, so other links
    // there are just as possible.
    let line = run.log.iter().rposition(|e| e.action == "line_added");
    let line = format!("/log/{}/detail", line.unwrap());
    opened.retain(|p| *p != format!("{line}/claims") && *p != format!("{line}/rests_on"));
    assert_eq!(opened, Vec::<String>::new());

    for bad in [
        json!(""),
        json!("not-a-date"),
        json!("2026-02-31T00:00:00Z"),
        json!("2026-01-01T00:00:00Z".to_string() + &"x".repeat(10_000)),
    ] {
        let mut copy = file.clone();
        copy["saved_at"] = bad;
        let copy: SavedRun = serde_json::from_value(copy).unwrap();
        assert!(store.open_run(&copy, Who::User).is_err());
    }
    // An agent can't have changed links the user set.
    let mut agent = run.clone();
    let row = agent.log.iter_mut().find(|e| e.action == "links_set");
    row.unwrap().who = "Analyst".into();
    assert!(store.open_run(&agent, Who::User).is_err());
    let mut twice = run.clone();
    twice.log.insert(1, twice.log[0].clone());
    assert!(store.open_run(&twice, Who::User).is_err());
}
