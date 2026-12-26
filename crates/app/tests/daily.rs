//! A paper is retracted after the report was made. Crossref and the mail
//! server are fake.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use agents::{Keys, Reply, Tier, Transport};
use app::{Alerts, Jobs, Limits, Mail, Post, Setup, check_papers, router, send_letters};
use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use search::{Fetch, Page};
use serde_json::{Value, json};
use server::{Store, User, Who};
use tekmerion_core::{Kind, NewClaim, NewLine, NewSource, Notice, Review, Verdict};
use tower::ServiceExt;

struct NoAi;

impl Transport for NoAi {
    async fn post(&self, _: &str, _: &[(&str, String)], _: &Value) -> Result<Reply, String> {
        panic!("this needs no AI")
    }
}

/// What Crossref answers for each DOI. Anything else is down.
#[derive(Clone, Default)]
struct Crossref {
    says: Arc<Mutex<HashMap<&'static str, &'static str>>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Crossref {
    fn set(&self, doi: &'static str, says: &'static str) {
        self.says.lock().unwrap().insert(doi, says);
    }
}

impl Fetch for Crossref {
    async fn get(&self, url: &str) -> Result<Page, String> {
        self.asked.lock().unwrap().push(url.to_string());
        let says = self.says.lock().unwrap();
        let found = says
            .iter()
            .find(|(doi, _)| url.ends_with(&doi.replace('/', "%2F")));
        let (_, says) = found.ok_or("no network")?;
        let message = match *says {
            "clear" => json!({}),
            kind => json!({ "updated-by": [{ "type": kind }] }),
        };
        Ok(Page {
            status: 200,
            content_type: String::new(),
            retry_after: None,
            body: json!({ "message": message }).to_string().into_bytes(),
        })
    }
}

#[derive(Default)]
struct Box {
    down: Mutex<bool>,
    letters: Mutex<Vec<(String, String, String)>>,
}

impl Mail for &Box {
    async fn send(&self, to: &str, text: String, off: &str) -> Result<(), String> {
        if *self.down.lock().unwrap() {
            return Err("no answer".into());
        }
        let letter = (to.to_string(), text, off.to_string());
        self.letters.lock().unwrap().push(letter);
        Ok(())
    }
}

type Program = (Store, Arc<Jobs<NoAi, Crossref>>, Router, Crossref);

fn program() -> Program {
    let store = Store::in_memory().unwrap();
    let web = Crossref::default();
    let setup = Setup {
        ai: NoAi,
        keys: Keys::default(),
        web: web.clone(),
        openalex_key: None,
        writer: Tier::Lite,
        limits: Limits::default(),
        private_ai: false,
        alerts: Arc::new(Alerts::new(None)),
    };
    let jobs = Jobs::new(store.clone(), agents::Store::in_memory().unwrap(), setup);
    let router = router(store.clone(), false, jobs.clone());
    (store, jobs, router, web)
}

/// Line 1 rests on both papers, line 2 only on the first, line 3 on line 2.
fn report(store: &Store, user: &User, kind: Kind) -> String {
    let id = store
        .create_for(user, kind, "Tutors", Who::User)
        .unwrap()
        .id;
    for (n, doi) in ["10.1/bad", "10.1/good"].iter().enumerate() {
        let new = NewSource {
            title: format!("Paper {n}"),
            doi: Some(doi.to_string()),
            ..NewSource::default()
        };
        let source_id = store.add_source(&id, new, Who::User).unwrap().id;
        let claim = NewClaim {
            source_id,
            text: "t".into(),
            quote: "q".into(),
        };
        let claim = store.add_claim(&id, claim, Who::User).unwrap().id;
        let review = Review {
            verdict: Verdict::Supported,
            origin: None,
            disputed_by: Vec::new(),
        };
        store.set_review(&id, &claim, review, Who::User).unwrap();
    }
    for (text, claims, rests_on) in [
        ("Both back this.", vec!["c1", "c2"], vec![]),
        ("Only one backs this.", vec!["c1"], vec![]),
        ("So this follows.", vec![], vec!["l2"]),
    ] {
        let owned = |ids: Vec<&str>| ids.into_iter().map(str::to_string).collect();
        let line = NewLine {
            text: text.into(),
            claims: owned(claims),
            rests_on: owned(rests_on),
        };
        store.add_line(&id, line, Who::User).unwrap();
    }
    id
}

fn post(mail: &Box) -> Post<&Box> {
    Post {
        mail,
        site: "https://site.example".into(),
    }
}

async fn send(
    router: &Router,
    method: &str,
    path: &str,
    cookie: &str,
    body: &str,
) -> (StatusCode, String) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json")
        .header("cookie", cookie)
        .body(Body::from(body.to_string()))
        .unwrap();
    let reply = router.clone().oneshot(request).await.unwrap();
    let status = reply.status();
    let bytes = reply.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8_lossy(&bytes).into())
}

/// Forgets that today's check was done.
fn next_day(store: &Store, web: &Crossref) {
    web.asked.lock().unwrap().clear();
    store.forget_chores().unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_new_retraction_is_found_saved_and_mailed_once() {
    let (store, jobs, router, web) = program();
    let me = store.sign_up("me@example.com", "a long password").unwrap();
    let other = store
        .sign_up("other@example.com", "a long password")
        .unwrap();
    let mine = report(&store, &me, Kind::Question);
    let draft = report(&store, &other, Kind::Draft);
    let mail = Box::default();

    web.set("10.1/bad", "clear");
    web.set("10.1/good", "clear");
    assert!(check_papers(&jobs).await.unwrap());
    assert_eq!(
        web.asked.lock().unwrap().len(),
        2,
        "one request for each paper"
    );
    send_letters(&store, &post(&mail)).await.unwrap();
    assert!(mail.letters.lock().unwrap().is_empty());
    // Once a day.
    web.set("10.1/bad", "retraction");
    assert!(check_papers(&jobs).await.unwrap());
    assert_eq!(web.asked.lock().unwrap().len(), 2);

    next_day(&store, &web);
    assert!(check_papers(&jobs).await.unwrap());
    let found = store.get(&mine).unwrap();
    assert_eq!(found.sources[0].notice, Notice::Retracted);
    assert_eq!(found.sources[1].notice, Notice::NoneFound);
    assert_eq!(store.log(&mine).unwrap().last().unwrap().who, "Daily check");

    // The mail server is down at first. Nothing gets lost.
    *mail.down.lock().unwrap() = true;
    assert!(send_letters(&store, &post(&mail)).await.is_err());
    *mail.down.lock().unwrap() = false;
    for _ in 0..2 {
        send_letters(&store, &post(&mail)).await.unwrap();
    }
    {
        let letters = mail.letters.lock().unwrap();
        assert_eq!(letters.len(), 2, "one for each user, once");
        let text = |to: &str| &letters.iter().find(|l| l.0 == to).unwrap().1;
        let text_for_me = text("me@example.com");
        assert!(text_for_me.contains("Paper: Paper 0"));
        assert!(text_for_me.contains("- Line 2: Only one backs this."));
        assert!(text_for_me.contains("- Line 3: So this follows."));
        assert!(!text_for_me.contains("Line 1"), "it has another source");
        // A private draft's words stay out of the email.
        let text_for_other = text("other@example.com");
        assert!(text_for_other.contains("- Line 2\n- Line 3\n"));
        assert!(!text_for_other.contains("backs this"));
    }

    // Taken back and retracted again: still the same news.
    for says in ["clear", "retraction"] {
        web.set("10.1/bad", says);
        next_day(&store, &web);
        assert!(check_papers(&jobs).await.unwrap());
    }
    send_letters(&store, &post(&mail)).await.unwrap();
    assert_eq!(mail.letters.lock().unwrap().len(), 2);

    // It is on the website too, for its owner only, and goes with the report.
    let cookie = format!("tekmerion_session={}", store.start_session(&me).unwrap());
    let (_, news) = send(&router, "GET", "/api/news", &cookie, "").await;
    let news: Value = serde_json::from_str(&news).unwrap();
    assert_eq!(news.as_array().unwrap().len(), 1);
    assert_eq!(
        (&news[0]["report"], &news[0]["lines"]),
        (&json!(mine), &json!(["l2", "l3"]))
    );
    let (status, _) = send(&router, "GET", "/api/news", "", "").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    store.delete(&mine).unwrap();
    assert!(store.news_for(&me).unwrap().is_empty());
    assert_eq!(store.news_for(&other).unwrap()[0].report, draft);
}

#[tokio::test(start_paused = true)]
async fn with_crossref_down_nothing_changes_and_it_is_tried_again() {
    let (store, jobs, _, web) = program();
    let me = store.sign_up("me@example.com", "a long password").unwrap();
    let mine = report(&store, &me, Kind::Question);
    store
        .set_notice(&mine, "s2", Notice::NoneFound, None, Who::User)
        .unwrap();
    assert!(!check_papers(&jobs).await.unwrap());
    assert_eq!(
        store.get(&mine).unwrap().sources[1].notice,
        Notice::NoneFound
    );
    // Still due, so it works as soon as Crossref is back.
    web.set("10.1/bad", "retraction");
    assert!(check_papers(&jobs).await.unwrap());
    assert_eq!(store.news_for(&me).unwrap().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn one_click_turns_the_emails_off() {
    let (store, jobs, router, web) = program();
    let me = store.sign_up("me@example.com", "a long password").unwrap();
    report(&store, &me, Kind::Question);
    web.set("10.1/bad", "retraction");
    web.set("10.1/good", "clear");
    check_papers(&jobs).await.unwrap();
    let mail = Box::default();
    send_letters(&store, &post(&mail)).await.unwrap();
    let off = mail.letters.lock().unwrap()[0].2.clone();
    let off = off.strip_prefix("https://site.example").unwrap();

    // A mail program that opens the link to check it changes nothing.
    let (status, page) = send(&router, "GET", off, "", "").await;
    assert!(status.is_success() && page.contains("<button>"));
    assert!(store.wants_mail(&me).unwrap());
    let (status, _) = send(&router, "POST", "/api/mail/off?key=wrong", "", "").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(store.wants_mail(&me).unwrap());
    let (status, _) = send(&router, "POST", off, "", "List-Unsubscribe=One-Click").await;
    assert_eq!(status, StatusCode::OK);
    assert!(!store.wants_mail(&me).unwrap());

    // News from now on is saved and not mailed, also not after turning it on.
    web.set("10.1/good", "retraction");
    next_day(&store, &web);
    check_papers(&jobs).await.unwrap();
    send_letters(&store, &post(&mail)).await.unwrap();
    let cookie = format!("tekmerion_session={}", store.start_session(&me).unwrap());
    let (_, setting) = send(&router, "PUT", "/api/mail", &cookie, r#"{"on":true}"#).await;
    assert_eq!(setting, r#"{"on":true}"#);
    send_letters(&store, &post(&mail)).await.unwrap();
    assert_eq!(mail.letters.lock().unwrap().len(), 1);
    assert_eq!(store.news_for(&me).unwrap().len(), 2);
}
