//! Who can see what, and what is left after a report is deleted.

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use server::{Store, Who, app};
use tekmerion_core::{Kind, NewClaim, NewLine, NewSource, Review, Suggestion, Verdict};
use tower::ServiceExt;

async fn send(
    app: &Router,
    cookie: &str,
    method: &str,
    path: &str,
    body: Value,
) -> (StatusCode, HeaderMap, Value) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json")
        .header("cookie", cookie)
        .body(Body::from(body.to_string()))
        .unwrap();
    let reply = app.clone().oneshot(request).await.unwrap();
    let (status, headers) = (reply.status(), reply.headers().clone());
    let bytes = reply.into_body().collect().await.unwrap().to_bytes();
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, headers, body)
}

fn person(email: &str, password: &str) -> Value {
    json!({ "email": email, "password": password })
}

fn cookie(headers: &HeaderMap) -> String {
    let all = headers["set-cookie"].to_str().unwrap();
    all.split(';').next().unwrap().to_string()
}

async fn join(app: &Router, email: &str) -> String {
    let me = person(email, "a long password");
    let (status, headers, _) = send(app, "", "POST", "/api/account", me).await;
    assert_eq!(status, StatusCode::CREATED);
    cookie(&headers)
}

async fn new_report(app: &Router, cookie: &str) -> String {
    let new = json!({ "kind": "draft", "title": "Mine" });
    let (status, _, report) = send(app, cookie, "POST", "/api/reports", new).await;
    assert_eq!(status, StatusCode::CREATED);
    format!("/api/reports/{}", report["id"].as_str().unwrap())
}

/// Every route that names a report, with a body that would be accepted.
fn routes(at: &str) -> Vec<(&'static str, String, Value)> {
    let links = json!({ "claims": [], "rests_on": [] });
    [
        ("GET", "", Value::Null),
        ("GET", "?at=1", Value::Null),
        ("GET", "/log", Value::Null),
        ("GET", "/saved-run", Value::Null),
        ("GET", "/standing", Value::Null),
        ("POST", "/sources", json!({ "title": "t" })),
        (
            "PUT",
            "/sources/s1/notice",
            json!({ "notice": "retracted" }),
        ),
        ("PUT", "/sources/s1/includes", json!({ "includes": [] })),
        (
            "PUT",
            "/sources/s1/crossed-out",
            json!({ "crossed_out": true }),
        ),
        ("POST", "/claims", json!({ "source_id": "s1", "text": "t" })),
        ("PUT", "/claims/c1/review", json!({ "verdict": "unclear" })),
        ("POST", "/lines", json!({ "text": "t" })),
        ("PUT", "/lines/l1/links", links),
        ("PUT", "/lines/l1/suggestion", json!({ "suggestion": null })),
        ("PUT", "/lines/l1/dropped", json!({ "dropped": true })),
        ("DELETE", "", Value::Null),
    ]
    .map(|(method, path, body)| (method, format!("{at}{path}"), body))
    .into()
}

#[tokio::test]
async fn nobody_can_open_or_change_someone_elses_report() {
    let app = app(Store::in_memory().unwrap(), false);
    let asha = join(&app, "asha@example.com").await;
    let ravi = join(&app, "ravi@example.com").await;
    let at = new_report(&app, &asha).await;
    // One of each, so a request that got through would change something.
    for (path, body) in [
        ("sources", json!({ "title": "t" })),
        ("claims", json!({ "source_id": "s1", "text": "t" })),
        ("lines", json!({ "text": "t" })),
    ] {
        let path = format!("{at}/{path}");
        let (status, ..) = send(&app, &asha, "POST", &path, body).await;
        assert_eq!(status, StatusCode::CREATED);
    }
    let (_, _, before) = send(&app, &asha, "GET", &format!("{at}/saved-run"), Value::Null).await;

    let missing = at.rsplit_once('/').unwrap().0.to_string() + "/no-such-report";
    for ((method, path, body), (_, none, _)) in routes(&at).into_iter().zip(routes(&missing)) {
        let (status, _, theirs) = send(&app, &ravi, method, &path, body.clone()).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}");
        // It looks just like a report that was never there.
        let (status, _, nothing) = send(&app, &ravi, method, &none, body.clone()).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {none}");
        let id = at.rsplit_once('/').unwrap().1;
        assert_eq!(
            theirs.to_string().replace(id, "no-such-report"),
            nothing.to_string()
        );
        for bad in ["", "tekmerion_session=", "tekmerion_session=made-up"] {
            let (status, ..) = send(&app, bad, method, &path, body.clone()).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
        }
    }
    let (_, _, list) = send(&app, &ravi, "GET", "/api/reports", Value::Null).await;
    assert_eq!(list, json!([]));
    let (_, _, list) = send(&app, &asha, "GET", "/api/reports", Value::Null).await;
    assert_eq!(list.as_array().unwrap().len(), 1);

    let (_, _, after) = send(&app, &asha, "GET", &format!("{at}/saved-run"), Value::Null).await;
    assert_eq!(before["report"], after["report"]);
    assert_eq!(before["log"], after["log"]);
    // All of them do work for the owner.
    for (method, path, body) in routes(&at) {
        let (status, _, reply) = send(&app, &asha, method, &path, body).await;
        assert!(status.is_success(), "{method} {path}: {reply}");
    }
}

#[tokio::test]
async fn a_saved_run_opens_for_the_one_who_opened_it() {
    let app = app(Store::in_memory().unwrap(), false);
    let asha = join(&app, "asha@example.com").await;
    let ravi = join(&app, "ravi@example.com").await;
    let at = new_report(&app, &asha).await;
    let (_, _, run) = send(&app, &asha, "GET", &format!("{at}/saved-run"), Value::Null).await;
    let (status, ..) = send(&app, "", "POST", "/api/saved-runs", run.clone()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, copy) = send(&app, &ravi, "POST", "/api/saved-runs", run).await;
    assert_eq!(status, StatusCode::CREATED);
    let copy = format!("/api/reports/{}", copy["id"].as_str().unwrap());
    let (status, ..) = send(&app, &ravi, "GET", &copy, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    let (status, ..) = send(&app, &asha, "GET", &copy, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_report_with_no_owner_is_closed_to_everyone() {
    let store = Store::in_memory().unwrap();
    let report = store.create(Kind::Question, "Old", Who::User).unwrap();
    let app = app(store, false);
    let asha = join(&app, "asha@example.com").await;
    let path = format!("/api/reports/{}", report.id);
    let (status, ..) = send(&app, &asha, "GET", &path, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, _, list) = send(&app, &asha, "GET", "/api/reports", Value::Null).await;
    assert_eq!(list, json!([]));
}

#[tokio::test]
async fn signing_in_and_out() {
    let app = app(Store::in_memory().unwrap(), true);
    let first = join(&app, " Asha@Example.com ").await;
    let session = "/api/session";
    let (status, headers, me) = send(
        &app,
        "",
        "POST",
        session,
        person("ASHA@example.com", "a long password"),
    )
    .await;
    assert_eq!(
        (status, &me),
        (StatusCode::OK, &json!({ "email": "asha@example.com" }))
    );
    let whole = headers["set-cookie"].to_str().unwrap();
    for part in ["HttpOnly", "SameSite=Lax", "Secure", "Path=/"] {
        assert!(whole.contains(part), "{whole}");
    }
    let second = cookie(&headers);
    assert_ne!(first, second);

    let other = format!("theme=dark; {second}");
    let (status, _, me) = send(&app, &other, "GET", session, Value::Null).await;
    assert_eq!(
        (status, &me["email"]),
        (StatusCode::OK, &json!("asha@example.com"))
    );

    // Signing out ends that session on the server too, and only that one.
    let (status, ..) = send(&app, &second, "DELETE", session, Value::Null).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, ..) = send(&app, &second, "GET", session, Value::Null).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, ..) = send(&app, &first, "GET", session, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn bad_accounts_are_refused() {
    let app = app(Store::in_memory().unwrap(), false);
    join(&app, "asha@example.com").await;
    let long = "x".repeat(201);
    for (email, password) in [
        ("ASHA@example.com", "another password"),
        ("asha", "a long password"),
        ("@example.com", "a long password"),
        ("a b@example.com", "a long password"),
        ("new@example.com", "short"),
        ("new@example.com", &long),
    ] {
        let new = person(email, password);
        let (status, _, reply) = send(&app, "", "POST", "/api/account", new).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{email} {reply}");
    }
}

#[tokio::test]
async fn guessing_a_password_is_stopped() {
    let app = app(Store::in_memory().unwrap(), false);
    join(&app, "asha@example.com").await;
    join(&app, "ravi@example.com").await;
    let mut replies = Vec::new();
    for email in ["asha@example.com", "nobody@example.com"] {
        for _ in 0..10 {
            let guess = person(email, "a wrong password");
            let (status, _, reply) = send(&app, "", "POST", "/api/session", guess).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED);
            replies.push(reply);
        }
    }
    // The answer doesn't show who has an account.
    replies.dedup();
    assert_eq!(replies.len(), 1);
    // Now even the right password has to wait, but only for this email.
    let right = person("asha@example.com", "a long password");
    let (status, ..) = send(&app, "", "POST", "/api/session", right).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    let other = person("ravi@example.com", "a long password");
    let (status, ..) = send(&app, "", "POST", "/api/session", other).await;
    assert_eq!(status, StatusCode::OK);
}

#[test]
fn an_old_session_ends_and_no_secret_is_in_the_file() {
    let path = std::env::temp_dir().join(format!("tekmerion-users-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let store = Store::open(&path).unwrap();
    let user = store
        .sign_up("asha@example.com", "a long password")
        .unwrap();
    let secret = store.start_session(&user).unwrap();
    assert_eq!(store.session_user(&secret).unwrap(), Some(user));

    let db = rusqlite::Connection::open(&path).unwrap();
    let saved: String = db
        .query_row("SELECT password || secret FROM users, sessions", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert!(saved.starts_with("$argon2id$"));
    assert!(!saved.contains("a long password") && !saved.contains(&secret));
    db.execute("UPDATE sessions SET expires_at = unixepoch() - 1", [])
        .unwrap();
    assert_eq!(store.session_user(&secret).unwrap(), None);
    let _ = std::fs::remove_file(path);
}

#[test]
fn a_deleted_report_leaves_no_text_in_the_files() {
    let folder = std::env::temp_dir().join(format!("tekmerion-delete-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir(&folder).unwrap();
    let store = Store::open(folder.join("t.db")).unwrap();
    let user = store
        .sign_up("asha@example.com", "a long password")
        .unwrap();
    // Every text has a mark in it. Long ones spill over to pages of their own.
    let fill = |mark: &str| -> String { (0..60).map(|n| format!("{mark}-{n:04} ")).collect() };
    let make = |mark: &str| {
        let id = store
            .create_for(&user, Kind::Draft, mark, Who::User)
            .unwrap()
            .id;
        for _ in 0..20 {
            let new = NewSource {
                title: fill(mark)[..400].into(),
                ..Default::default()
            };
            let source_id = store.add_source(&id, new, Who::User).unwrap().id;
            let new = NewClaim {
                source_id,
                text: fill(mark),
                quote: fill(mark),
            };
            let claim = store.add_claim(&id, new, Who::User).unwrap().id;
            let review = Review {
                verdict: Verdict::Supported,
                origin: None,
                disputed_by: vec![],
            };
            store.set_review(&id, &claim, review, Who::User).unwrap();
            let new = NewLine {
                text: fill(mark),
                claims: vec![claim.clone()],
                rests_on: vec![],
            };
            let line = store.add_line(&id, new, Who::User).unwrap().id;
            let new = Suggestion {
                text: fill(mark),
                claims: vec![claim],
            };
            store.suggest(&id, &line, Some(new), Who::User).unwrap();
        }
        id
    };
    let count = |mark: &str| -> usize {
        std::fs::read_dir(&folder)
            .unwrap()
            .map(|file| std::fs::read(file.unwrap().path()).unwrap())
            .map(|bytes| {
                bytes
                    .windows(mark.len())
                    .filter(|w| *w == mark.as_bytes())
                    .count()
            })
            .sum()
    };
    let (gone, kept) = (make("GOINGAWAY"), make("STAYSHERE"));
    let before = store.save_run(&kept).unwrap();
    assert!(count("GOINGAWAY") > 0);

    // The database is still open, as it is on a running server.
    store.delete(&gone).unwrap();
    assert_eq!(count("GOINGAWAY"), 0);
    assert!(count("STAYSHERE") > 0);
    assert!(store.get(&gone).is_err() && store.log(&gone).is_err());
    assert!(store.delete(&gone).is_err());
    let after = store.save_run(&kept).unwrap();
    assert_eq!((before.report, before.log), (after.report, after.log));

    let db = rusqlite::Connection::open(folder.join("t.db")).unwrap();
    assert!(db.execute("DELETE FROM log", []).is_err());
    drop((db, store));
    let _ = std::fs::remove_dir_all(folder);
}
