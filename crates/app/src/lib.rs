//! Puts the backend, the agents and the search together. The routes are in the
//! README in this folder.

mod alerts;
mod daily;
mod jobs;
mod limits;
mod mail;

use std::sync::Arc;

use agents::{Run, Transport};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::Html;
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use search::Fetch;
use serde::{Deserialize, Serialize};
use server::{Body, Job, News, Result, Store, User, run as blocking};

pub use alerts::Alerts;
pub use daily::{Post, back_up_daily, check_papers, check_papers_daily, send_letters};
pub use jobs::{Jobs, Setup};
pub use limits::Limits;
pub use mail::{Mail, Smtp};

pub fn router<T, H>(store: Store, https: bool, jobs: Arc<Jobs<T, H>>) -> Router
where
    T: Transport + 'static,
    H: Fetch + 'static,
{
    let more = Router::new()
        .route("/api/runs", get(list::<T, H>).post(ask::<T, H>))
        .route("/api/runs/{run}", get(show::<T, H>).delete(delete::<T, H>))
        .route("/api/runs/{run}/plan", put(approve::<T, H>))
        .route("/api/runs/{run}/resume", post(resume::<T, H>))
        .route("/api/runs/{run}/search-again", post(search_again::<T, H>))
        .route("/api/reports/{report}/repairs", post(repair::<T, H>))
        .with_state(jobs)
        .merge(
            Router::new()
                .route("/api/news", get(news))
                .route("/api/mail", get(wants_mail).put(set_mail))
                .with_state(store.clone()),
        );
    // Whoever has the key from an email doesn't need to sign in.
    let open = Router::new()
        .route("/api/mail/off", get(ask_mail_off).post(mail_off))
        .with_state(store.clone());
    server::app_with(store, https, more).merge(open)
}

type App<T, H> = State<Arc<Jobs<T, H>>>;
type Me = Extension<User>;
/// The work goes on after the answer.
type Started = Result<(StatusCode, Json<Job>)>;

#[derive(Serialize)]
struct Progress {
    #[serde(flatten)]
    job: Job,
    /// What the agents have so far. `null` for a repair.
    run: Option<Run>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ask {
    question: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    plan: Vec<String>,
}

fn started(job: Job) -> Started {
    Ok((StatusCode::ACCEPTED, Json(job)))
}

async fn list<T, H>(State(jobs): App<T, H>, Extension(me): Me) -> Result<Json<Vec<Job>>>
where
    T: Transport + 'static,
    H: Fetch + 'static,
{
    Ok(Json(jobs.list(me).await?))
}

async fn ask<T, H>(State(jobs): App<T, H>, Extension(me): Me, Body(new): Body<Ask>) -> Started
where
    T: Transport + 'static,
    H: Fetch + 'static,
{
    started(jobs.ask(me, new.question).await?)
}

async fn show<T, H>(
    State(jobs): App<T, H>,
    Extension(me): Me,
    Path(id): Path<String>,
) -> Result<Json<Progress>>
where
    T: Transport + 'static,
    H: Fetch + 'static,
{
    let (job, run) = jobs.show(me, id).await?;
    Ok(Json(Progress { job, run }))
}

async fn delete<T, H>(
    State(jobs): App<T, H>,
    Extension(me): Me,
    Path(id): Path<String>,
) -> Result<StatusCode>
where
    T: Transport + 'static,
    H: Fetch + 'static,
{
    jobs.delete(me, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn approve<T, H>(
    State(jobs): App<T, H>,
    Extension(me): Me,
    Path(id): Path<String>,
    Body(new): Body<Plan>,
) -> Started
where
    T: Transport + 'static,
    H: Fetch + 'static,
{
    started(jobs.approve(me, id, new.plan).await?)
}

async fn resume<T, H>(State(jobs): App<T, H>, Extension(me): Me, Path(id): Path<String>) -> Started
where
    T: Transport + 'static,
    H: Fetch + 'static,
{
    started(jobs.resume(me, id).await?)
}

async fn search_again<T, H>(
    State(jobs): App<T, H>,
    Extension(me): Me,
    Path(id): Path<String>,
) -> Started
where
    T: Transport + 'static,
    H: Fetch + 'static,
{
    started(jobs.search_again(me, id).await?)
}

async fn repair<T, H>(
    State(jobs): App<T, H>,
    Extension(me): Me,
    Path(report): Path<String>,
) -> Started
where
    T: Transport + 'static,
    H: Fetch + 'static,
{
    started(jobs.repair(me, report).await?)
}

/// Retractions found after the user's reports were made.
async fn news(State(s): State<Store>, Extension(me): Me) -> Result<Json<Vec<News>>> {
    Ok(Json(blocking(s, move |s| s.news_for(&me)).await?))
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct MailSetting {
    on: bool,
}

async fn wants_mail(State(s): State<Store>, Extension(me): Me) -> Result<Json<MailSetting>> {
    let on = blocking(s, move |s| s.wants_mail(&me)).await?;
    Ok(Json(MailSetting { on }))
}

async fn set_mail(
    State(s): State<Store>,
    Extension(me): Me,
    Body(new): Body<MailSetting>,
) -> Result<Json<MailSetting>> {
    let on = new.on;
    blocking(s, move |s| s.set_mail(&me, on)).await?;
    Ok(Json(new))
}

#[derive(Deserialize)]
struct MailKey {
    key: String,
}

fn page(inside: &str) -> Html<String> {
    Html(format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width\">\
         <title>Tekmerion emails</title>{inside}</html>"
    ))
}

/// Only a page with a button. Mail programs open links by themselves to check
/// them, and that must not turn anything off.
async fn ask_mail_off() -> Html<String> {
    page(
        "<p>Stop emails about retracted papers in your reports?</p>\
         <form method=\"post\"><button>Stop the emails</button></form>",
    )
}

async fn mail_off(
    State(s): State<Store>,
    Query(MailKey { key }): Query<MailKey>,
) -> Result<(StatusCode, Html<String>)> {
    Ok(match blocking(s, move |s| s.mail_off(&key)).await? {
        true => (
            StatusCode::OK,
            page("<p>Done. You won't get these emails any more.</p>"),
        ),
        false => (
            StatusCode::NOT_FOUND,
            page("<p>This link doesn't work. Sign in to change your emails.</p>"),
        ),
    })
}
