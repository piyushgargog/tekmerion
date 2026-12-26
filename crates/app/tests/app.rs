//! From a question to a repaired report, over HTTP. The AI and the web are fake.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agents::{Keys, Reply, Tier, Transport};
use app::{Alerts, Jobs, Limits, Setup, router};
use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use search::{Fetch, Page};
use serde_json::{Value, json};
use server::Store;
use tower::ServiceExt;

const QUOTE: &str = "Students who used the tutor scored higher on the final test.";
const TOKENS: u64 = 100;

#[derive(Clone, Copy, PartialEq)]
enum Mood {
    Fine,
    Hangs,
    Panics,
}

/// Answers each agent the way a good model would.
#[derive(Clone)]
struct Ai {
    mood: Mood,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Transport for Ai {
    async fn post(&self, url: &str, _: &[(&str, String)], body: &Value) -> Result<Reply, String> {
        self.asked.lock().unwrap().push(body.to_string());
        match self.mood {
            Mood::Fine => {}
            Mood::Hangs => std::future::pending().await,
            Mood::Panics => panic!("a bug, on purpose"),
        }
        let body = if url.contains("groq") {
            let prompt = body["messages"][0]["content"].as_str().unwrap();
            let answers: Vec<Value> = (0..prompt.matches("\"n\":").count())
                .map(|n| json!({ "n": n, "answer": { "verdict": "supported" } }))
                .collect();
            let text = json!({ "answers": answers }).to_string();
            json!({ "choices": [{ "finish_reason": "stop", "message": { "content": text } }],
                    "usage": { "total_tokens": TOKENS } })
        } else {
            let wanted = &body["response_format"]["schema"]["properties"];
            let has = |name: &str| wanted.get(name).is_some();
            let text = if has("parts") {
                json!({ "parts": ["AI tutors and test scores"] })
            } else if has("claims") {
                json!({ "claims": [{ "text": "Tutoring helped.", "quote": QUOTE }] })
            } else if has("lines") {
                lines(body["input"].as_str().unwrap())
            } else {
                json!({ "links": [] })
            };
            json!({ "status": "completed", "usage": { "total_tokens": TOKENS },
                    "steps": [{ "type": "model_output",
                                "content": [{ "type": "text", "text": text.to_string() }] }] })
        };
        Ok(Reply {
            status: 200,
            retry_after: None,
            body,
        })
    }
}

/// One line per claim, or new words for each fallen line from the first claim.
fn lines(prompt: &str) -> Value {
    let list = |text: &str| -> Vec<Value> {
        let mut found = serde_json::Deserializer::from_str(text).into_iter();
        found.next().unwrap().unwrap()
    };
    let claims = list(prompt.split_once("CLAIMS:\n").unwrap().1);
    let line = |id: &Value, text: &str, claim: &Value| json!({ "id": id, "text": text, "claims": [claim["id"]] });
    let made: Vec<Value> = match prompt.split_once("claims list:\n") {
        Some((_, fallen)) => list(fallen)
            .iter()
            .map(|l| line(&l["id"], "New words.", &claims[0]))
            .collect(),
        None => claims
            .iter()
            .map(|c| line(&json!(""), "Tutors help.", c))
            .collect(),
    };
    json!({ "lines": made })
}

/// The first search finds one open paper and one behind a wall. Later ones
/// find another open paper.
#[derive(Clone, Default)]
struct Web(Arc<AtomicUsize>);

fn work(doi: &str, title: &str) -> Value {
    json!({ "display_name": title, "doi": format!("https://doi.org/{doi}"),
            "publication_year": 2025, "authorships": [{ "author": { "display_name": "Ada Rao" } }],
            "primary_location": { "landing_page_url": format!("https://example.org/{doi}") } })
}

impl Fetch for Web {
    async fn get(&self, url: &str) -> Result<Page, String> {
        let (status, kind, body) = if url.contains("api.openalex.org") {
            let found = match self.0.fetch_add(1, Ordering::SeqCst) {
                0 => json!([
                    work("10.1/first", "First"),
                    work("10.1/wall", "Behind a wall")
                ]),
                _ => json!([work("10.1/second", "Second")]),
            };
            (
                200,
                "application/json",
                json!({ "results": found }).to_string(),
            )
        } else if url.contains("api.crossref.org") {
            (
                200,
                "application/json",
                json!({ "message": {} }).to_string(),
            )
        } else if url.contains("doi.org/10.1/wall") {
            (403, "text/html", String::new())
        } else if url.contains("doi.org/") {
            (200, "text/plain", format!("A trial. {QUOTE} The end."))
        } else {
            (404, "", String::new())
        };
        Ok(Page {
            status,
            content_type: kind.into(),
            retry_after: None,
            body: body.into_bytes(),
        })
    }
}

/// The program on one database file. `open` it again for a restart.
struct Program {
    router: Router,
    store: Store,
    jobs: Arc<Jobs<Ai, Web>>,
    asked: Arc<Mutex<Vec<String>>>,
}

fn open(file: &Path, mood: Mood, limits: Limits) -> Program {
    let store = Store::open(file).unwrap();
    let runs = agents::Store::open(file).unwrap();
    let asked = Arc::default();
    let setup = Setup {
        ai: Ai {
            mood,
            asked: Arc::clone(&asked),
        },
        keys: Keys {
            gemini: Some("test".into()),
            groq: Some("test".into()),
        },
        web: Web::default(),
        openalex_key: None,
        writer: Tier::Lite,
        limits,
        private_ai: false,
        alerts: Arc::new(Alerts::new(None)),
    };
    let jobs = Jobs::new(store.clone(), runs, setup);
    Program {
        router: router(store.clone(), false, jobs.clone()),
        store,
        jobs,
        asked,
    }
}

struct File(PathBuf);

impl File {
    fn new(name: &str) -> Self {
        let name = format!("tekmerion-app-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn db(&self) -> PathBuf {
        self.0.join("test.db")
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn send(
    router: &Router,
    cookie: &str,
    method: &str,
    path: &str,
    body: Value,
) -> (StatusCode, Value, String) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json")
        .header("cookie", cookie)
        .body(Body::from(body.to_string()))
        .unwrap();
    let reply = router.clone().oneshot(request).await.unwrap();
    let status = reply.status();
    let cookie = reply.headers().get("set-cookie");
    let cookie = cookie.map(|c| c.to_str().unwrap().split(';').next().unwrap().to_string());
    let bytes = reply.into_body().collect().await.unwrap().to_bytes();
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, body, cookie.unwrap_or_default())
}

async fn sign_up(program: &Program, email: &str) -> String {
    let new = json!({ "email": email, "password": "a long password" });
    let (status, _, cookie) = send(&program.router, "", "POST", "/api/account", new).await;
    assert_eq!(status, StatusCode::CREATED);
    cookie
}

/// Asks for a report and returns the path of the run.
async fn ask(program: &Program, me: &str) -> String {
    let new = json!({ "question": "Do AI tutors help a secret school?" });
    let (status, job, _) = send(&program.router, me, "POST", "/api/runs", new).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{job}");
    format!("/api/runs/{}", job["id"].as_str().unwrap())
}

/// Waits until the job stops, and returns it.
async fn settled(program: &Program, me: &str, run: &str) -> Value {
    for _ in 0..2_000 {
        let (_, job, _) = send(&program.router, me, "GET", run, Value::Null).await;
        if !matches!(job["state"].as_str(), Some("queued" | "working")) {
            return job;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{run} never stopped");
}

async fn approve(program: &Program, me: &str, run: &str) -> Value {
    let plan = json!({ "plan": ["AI tutors and test scores"] });
    let path = format!("{run}/plan");
    let (status, reply, _) = send(&program.router, me, "PUT", &path, plan).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{reply}");
    settled(program, me, run).await
}

#[tokio::test(start_paused = true)]
async fn a_question_becomes_a_report_and_new_proof_is_found() {
    let file = File::new("whole");
    let program = open(&file.db(), Mood::Fine, Limits::default());
    let me = sign_up(&program, "me@example.com").await;
    let other = sign_up(&program, "other@example.com").await;

    let run = ask(&program, &me).await;
    let job = settled(&program, &me, &run).await;
    assert_eq!(job["state"], "needs_user", "{job}");
    assert_eq!(job["run"]["plan"], json!(["AI tutors and test scores"]));
    assert!(job["report"].is_null());

    // Nobody else can see or change it.
    for (method, path) in [
        ("GET", run.clone()),
        ("DELETE", run.clone()),
        ("POST", format!("{run}/resume")),
    ] {
        let (status, _, _) = send(&program.router, &other, method, &path, Value::Null).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}");
    }
    let (status, _, _) = send(&program.router, "", "GET", &run, Value::Null).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let job = approve(&program, &me, &run).await;
    assert_eq!(job["state"], "done", "{job}");
    // Plan, one paper, check, write. With one line there is nothing to link.
    assert_eq!(job["tokens"], 4 * TOKENS);
    let at = format!("/api/reports/{}", job["report"].as_str().unwrap());
    let (_, report, _) = send(&program.router, &me, "GET", &at, Value::Null).await;
    assert_eq!(report["lines"][0]["text"], "Tutors help.");
    assert_eq!(report["claims"][0]["quote"], QUOTE);
    let source = &report["sources"][0];
    assert_eq!(source["doi"], "10.1/first");
    assert_eq!(source["url"], "https://doi.org/10.1/first");
    assert_eq!(source["notice"], "none_found");
    assert_eq!(source["authors"], json!(["Ada Rao"]));
    // The one we couldn't open is listed, with the reason.
    assert_eq!(report["sources"][1]["title"], "Behind a wall");
    let (_, log, _) = send(
        &program.router,
        &me,
        "GET",
        &format!("{at}/log"),
        Value::Null,
    )
    .await;
    assert!(
        log.to_string()
            .contains("s2 was found but not used: couldn't open"),
        "{log}"
    );
    let (status, _, _) = send(&program.router, &other, "GET", &at, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Cross out the only source. The agents find another paper.
    let cross = format!("{at}/sources/s1/crossed-out");
    send(
        &program.router,
        &me,
        "PUT",
        &cross,
        json!({ "crossed_out": true }),
    )
    .await;
    let repairs = format!("{at}/repairs");
    let (status, _, _) = send(&program.router, &other, "POST", &repairs, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, job, _) = send(&program.router, &me, "POST", &repairs, Value::Null).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let repair = format!("/api/runs/{}", job["id"].as_str().unwrap());
    let job = settled(&program, &me, &repair).await;
    assert_eq!(
        (&job["state"], &job["message"]),
        (&json!("done"), &Value::Null)
    );

    let (_, report, _) = send(&program.router, &me, "GET", &at, Value::Null).await;
    let line = &report["lines"][0];
    assert_eq!(
        line["text"], "Tutors help.",
        "the line itself never changes"
    );
    assert_eq!(
        line["suggestion"],
        json!({ "text": "New words.", "claims": ["c2"] })
    );
    assert_eq!(report["claims"][1]["source_id"], "s3");
    let (_, now, _) = send(
        &program.router,
        &me,
        "GET",
        &format!("{at}/standing"),
        Value::Null,
    )
    .await;
    assert_eq!(
        (&now[0]["state"], &now[0]["offer_suggestion"]),
        (&json!("falls"), &json!(true))
    );

    // Cross that one out too. The next search finds nothing new.
    let cross = format!("{at}/sources/s3/crossed-out");
    send(
        &program.router,
        &me,
        "PUT",
        &cross,
        json!({ "crossed_out": true }),
    )
    .await;
    let (_, job, _) = send(&program.router, &me, "POST", &repairs, Value::Null).await;
    let repair = format!("/api/runs/{}", job["id"].as_str().unwrap());
    let job = settled(&program, &me, &repair).await;
    assert_eq!(job["state"], "done", "{job}");
    assert!(
        job["message"]
            .as_str()
            .unwrap()
            .contains("no new proof for l1")
    );
    let (_, report, _) = send(&program.router, &me, "GET", &at, Value::Null).await;
    assert_eq!(
        report["sources"].as_array().unwrap().len(),
        3,
        "saved a paper twice"
    );
    assert_eq!(
        report["claims"].as_array().unwrap().len(),
        2,
        "saved a quote twice"
    );
}

#[tokio::test(start_paused = true)]
async fn a_private_draft_never_reaches_the_ai() {
    let file = File::new("private");
    let program = open(&file.db(), Mood::Fine, Limits::default());
    let me = sign_up(&program, "me@example.com").await;
    let new = json!({ "kind": "draft", "title": "My thesis" });
    let (_, report, _) = send(&program.router, &me, "POST", "/api/reports", new).await;
    let path = format!("/api/reports/{}/repairs", report["id"].as_str().unwrap());
    let (status, reply, _) = send(&program.router, &me, "POST", &path, Value::Null).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(reply["error"].as_str().unwrap().contains("private draft"));
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(program.asked.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_spending_limit_stops_a_run_and_it_carries_on_after_a_restart() {
    let file = File::new("limit");
    let few = Limits {
        report: TOKENS as i64,
        day: 1_000_000,
    };
    let program = open(&file.db(), Mood::Fine, few);
    let me = sign_up(&program, "me@example.com").await;
    let run = ask(&program, &me).await;
    settled(&program, &me, &run).await;
    let job = approve(&program, &me, &run).await;
    assert_eq!(job["state"], "paused", "{job}");
    assert!(
        job["message"]
            .as_str()
            .unwrap()
            .contains("This report has used")
    );
    assert_eq!(program.asked.lock().unwrap().len(), 1);

    let short_day = Limits {
        report: 1_000_000,
        day: TOKENS as i64,
    };
    let program = open(&file.db(), Mood::Fine, short_day);
    let resume = format!("{run}/resume");
    send(&program.router, &me, "POST", &resume, Value::Null).await;
    let job = settled(&program, &me, &run).await;
    assert!(
        job["message"]
            .as_str()
            .unwrap()
            .contains("Today's AI budget")
    );
    assert_eq!(program.asked.lock().unwrap().len(), 0);

    let program = open(&file.db(), Mood::Fine, Limits::default());
    send(&program.router, &me, "POST", &resume, Value::Null).await;
    let job = settled(&program, &me, &run).await;
    assert_eq!(job["state"], "done", "{job}");
    let (status, _, _) = send(&program.router, &me, "POST", &resume, Value::Null).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test(start_paused = true)]
async fn a_run_cut_off_by_a_restart_carries_on_by_itself() {
    let file = File::new("restart");
    let program = open(&file.db(), Mood::Hangs, Limits::default());
    let me = sign_up(&program, "me@example.com").await;
    let run = ask(&program, &me).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let (_, job, _) = send(&program.router, &me, "GET", &run, Value::Null).await;
    assert_eq!(job["state"], "working");

    let program = open(&file.db(), Mood::Fine, Limits::default());
    assert_eq!(program.jobs.recover().unwrap(), 1);
    let job = settled(&program, &me, &run).await;
    assert_eq!(job["state"], "needs_user", "{job}");
}

#[tokio::test(start_paused = true)]
async fn one_job_for_each_user_and_a_long_one_blocks_nobody() {
    let file = File::new("queue");
    let program = open(&file.db(), Mood::Hangs, Limits::default());
    let me = sign_up(&program, "me@example.com").await;
    let run = ask(&program, &me).await;
    let new = json!({ "question": "Another one?" });
    let (status, reply, _) = send(&program.router, &me, "POST", "/api/runs", new.clone()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{reply}");
    let other = sign_up(&program, "other@example.com").await;
    ask(&program, &other).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(program.asked.lock().unwrap().len(), 2);

    // Deleting one that is going stops it, and makes room.
    let (status, _, _) = send(&program.router, &me, "DELETE", &run, Value::Null).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = send(&program.router, &me, "GET", &run, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = send(&program.router, &me, "POST", "/api/runs", new).await;
    assert_eq!(status, StatusCode::ACCEPTED);
}

#[tokio::test(start_paused = true)]
async fn a_crash_ends_as_failed_and_not_as_working() {
    let file = File::new("crash");
    let program = open(&file.db(), Mood::Panics, Limits::default());
    let me = sign_up(&program, "me@example.com").await;
    let run = ask(&program, &me).await;
    let job = settled(&program, &me, &run).await;
    assert_eq!(job["state"], "failed", "{job}");
}

#[tokio::test(start_paused = true)]
async fn deleting_a_report_leaves_nothing_of_the_run_in_the_file() {
    let file = File::new("delete");
    let program = open(&file.db(), Mood::Fine, Limits::default());
    let me = sign_up(&program, "me@example.com").await;
    let run = ask(&program, &me).await;
    settled(&program, &me, &run).await;
    let job = approve(&program, &me, &run).await;
    let holds = |text: &str| {
        std::fs::read_dir(&file.0).unwrap().any(|f| {
            let bytes = std::fs::read(f.unwrap().path()).unwrap();
            bytes.windows(text.len()).any(|w| w == text.as_bytes())
        })
    };
    assert!(holds("a secret school") && holds(QUOTE));

    let at = format!("/api/reports/{}", job["report"].as_str().unwrap());
    let (status, _, _) = send(&program.router, &me, "DELETE", &at, Value::Null).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = send(&program.router, &me, "GET", &run, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(!holds("a secret school") && !holds(QUOTE));

    // An agent that was still busy can't bring it back.
    let id = run.rsplit('/').next().unwrap();
    let late = agents::Run::new(id, "a secret school", Vec::new());
    assert!(agents::Store::open(file.db()).unwrap().save(&late).is_err());
    // What it cost is still counted for the day.
    let id = program.store.start_job(
        &program
            .store
            .session_user(me.split_once('=').unwrap().1)
            .unwrap()
            .unwrap(),
        server::JobKind::Report,
        "q",
        None,
    );
    assert_eq!(
        program.store.spent(&id.unwrap().id).unwrap(),
        (0, 4 * TOKENS as i64)
    );
}
