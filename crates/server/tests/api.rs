//! The API on a database in memory. No network.

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use server::{Store, Who, app};
use tekmerion_core::{Kind, Links, NewClaim, NewLine, NewSource, Report};
use tower::ServiceExt;

const EXAMPLE: &str = include_str!("../../core/example-report.json");

async fn send(app: &Router, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let reply = app.clone().oneshot(request).await.unwrap();
    let status = reply.status();
    let bytes = reply.into_body().collect().await.unwrap().to_bytes();
    let body = serde_json::from_slice(&bytes)
        .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into()));
    (status, body)
}

async fn ok(app: &Router, method: &str, path: &str, body: Value) -> Value {
    let (status, reply) = send(app, method, path, body).await;
    assert!(status.is_success(), "{method} {path}: {status} {reply}");
    reply
}

/// A report with two sources, two claims and two lines. Returns its path.
async fn small(app: &Router) -> String {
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
        ok(app, "POST", &format!("{at}/claims"), claim).await;
    }
    let line = json!({ "text": "A.", "claims": ["c1", "c2"] });
    ok(app, "POST", &format!("{at}/lines"), line).await;
    let line = json!({ "text": "So B.", "rests_on": ["l1"] });
    ok(app, "POST", &format!("{at}/lines"), line).await;
    at
}

#[tokio::test]
async fn the_example_can_be_built_through_the_api() {
    let app = app(Store::in_memory().unwrap());
    let example: Value = serde_json::from_str(EXAMPLE).unwrap();
    let list = |key: &str| example[key].as_array().unwrap().clone();
    let pick = |item: &Value, keys: &[&str]| -> Value {
        keys.iter()
            .map(|k| (k.to_string(), item[*k].clone()))
            .collect()
    };

    let report = ok(
        &app,
        "POST",
        "/api/reports",
        pick(&example, &["kind", "title"]),
    )
    .await;
    let at = format!("/api/reports/{}", report["id"].as_str().unwrap());
    for s in list("sources") {
        let new = pick(&s, &["title", "authors", "year", "doi", "url"]);
        ok(&app, "POST", &format!("{at}/sources"), new).await;
    }
    for s in list("sources") {
        let one = format!("{at}/sources/{}", s["id"].as_str().unwrap());
        let notice = json!({ "notice": s["notice"], "date": s["notice_date"] });
        ok(&app, "PUT", &format!("{one}/notice"), notice).await;
        ok(
            &app,
            "PUT",
            &format!("{one}/includes"),
            pick(&s, &["includes"]),
        )
        .await;
        ok(
            &app,
            "PUT",
            &format!("{one}/crossed-out"),
            pick(&s, &["crossed_out"]),
        )
        .await;
    }
    for c in list("claims") {
        let new = pick(&c, &["source_id", "text", "quote"]);
        let made = ok(&app, "POST", &format!("{at}/claims"), new).await;
        let review = format!("{at}/claims/{}/review", made["id"].as_str().unwrap());
        if !c["review"].is_null() {
            ok(&app, "PUT", &review, c["review"].clone()).await;
        }
    }
    for l in list("lines") {
        let new = pick(&l, &["text", "claims", "rests_on"]);
        let made = ok(&app, "POST", &format!("{at}/lines"), new).await;
        let suggestion = format!("{at}/lines/{}/suggestion", made["id"].as_str().unwrap());
        ok(&app, "PUT", &suggestion, pick(&l, &["suggestion"])).await;
    }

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
    let app = app(Store::in_memory().unwrap());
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
    let app = app(Store::in_memory().unwrap());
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
            422,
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
            422,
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
    let app = app(Store::in_memory().unwrap());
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
    let app = app(Store::in_memory().unwrap());
    let title = "क्या AI से पढ़ाई बेहतर होती है? “हाँ” 🙂";
    let new = json!({ "kind": "question", "title": title });
    let made = ok(&app, "POST", "/api/reports", new).await;
    let path = format!("/api/reports/{}", made["id"].as_str().unwrap());
    assert_eq!(ok(&app, "GET", &path, Value::Null).await["title"], title);
}

#[tokio::test]
async fn standing_follows_what_is_saved() {
    let app = app(Store::in_memory().unwrap());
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
