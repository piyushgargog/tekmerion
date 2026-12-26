//! Puts the backend, the agents and the search together. The routes are in the
//! README in this folder.

mod alerts;
mod daily;
mod jobs;
mod limits;

use std::sync::Arc;

use agents::{Run, Transport};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use search::Fetch;
use serde::{Deserialize, Serialize};
use server::{Body, Job, Result, Store, User};

pub use alerts::Alerts;
pub use daily::back_up_daily;
pub use jobs::{Jobs, Setup};
pub use limits::Limits;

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
        .with_state(jobs);
    server::app_with(store, https, more)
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
