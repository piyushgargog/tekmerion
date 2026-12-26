//! The claim record over HTTP. See the README in this folder for the routes.
//!
//! Agents run in the same program and use [`Store`] directly, with their name.
//! Whatever comes in over HTTP is logged as the user.

mod accounts;
mod backup;
mod jobs;
mod news;
mod store;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, FromRef, FromRequest, Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router, middleware};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tekmerion_core::{
    Claim, Kind, Line, Links, NewClaim, NewLine, NewSource, Notice, Problem, Report, Review,
    Source, Standing, Suggestion,
};

pub use accounts::User;
pub use backup::restore;
pub use jobs::{Job, JobKind, JobState};
pub use news::{Letter, LetterItem, News, Watched};
pub use store::{Entry, Error, SavedRun, Store, Summary, Who};

/// In bytes. Other requests stay at the usual 2 MB.
const MAX_SAVED_RUN: usize = 32 * 1024 * 1024;

#[derive(Clone)]
struct AppState {
    store: Store,
    guard: Arc<accounts::Guard>,
    https: bool,
}

impl FromRef<AppState> for Store {
    fn from_ref(app: &AppState) -> Self {
        app.store.clone()
    }
}

/// `https`: whether people reach it over https. The sign-in cookie is then
/// never sent without it.
pub fn app(store: Store, https: bool) -> Router {
    app_with(store, https, Router::new())
}

/// The same with `more` routes, which also need a session. Their handlers get
/// the [`User`] as an extension, and `{report}` in a path is always the user's
/// own report. They check any other id themselves.
pub fn app_with(store: Store, https: bool, more: Router) -> Router {
    let state = AppState {
        store,
        guard: accounts::Guard::new(),
        https,
    };
    let report = Router::new()
        .route("/", get(get_report).delete(delete_report))
        .route("/log", get(get_log))
        .route("/saved-run", get(save_run))
        .route("/standing", get(get_standing))
        .route("/sources", post(add_source))
        .route("/sources/{item}/notice", put(set_notice))
        .route("/sources/{item}/includes", put(set_includes))
        .route("/sources/{item}/crossed-out", put(cross_out))
        .route("/claims", post(add_claim))
        .route("/claims/{item}/review", put(set_review))
        .route("/lines", post(add_line))
        .route("/lines/{item}/links", put(set_links))
        .route("/lines/{item}/suggestion", put(suggest))
        .route("/lines/{item}/dropped", put(drop_line));
    // Every route in here needs a session, and `{report}` must be the user's own.
    let private = Router::new()
        .route("/api/session", get(accounts::who_am_i))
        .route("/api/reports", get(list_reports).post(create_report))
        .route(
            "/api/saved-runs",
            post(open_run).layer(DefaultBodyLimit::max(MAX_SAVED_RUN)),
        )
        .nest("/api/reports/{report}", report)
        .merge(more.with_state(()))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            accounts::signed_in,
        ));
    Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/api/account", post(accounts::sign_up))
        .route(
            "/api/session",
            post(accounts::sign_in).delete(accounts::sign_out),
        )
        .merge(private)
        .with_state(state)
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Error::Problem(p @ Problem::NotFound(_)) => (StatusCode::NOT_FOUND, p.to_string()),
            Error::Problem(p @ Problem::Invalid(_)) => (StatusCode::BAD_REQUEST, p.to_string()),
            e @ (Error::NotSignedIn | Error::WrongPassword) => {
                (StatusCode::UNAUTHORIZED, e.to_string())
            }
            e @ Error::TooManyTries => (StatusCode::TOO_MANY_REQUESTS, e.to_string()),
            Error::Database(m) => {
                // The details are for us, not for the caller.
                eprintln!("database error: {m}");
                let message = "something went wrong on our side".to_string();
                (StatusCode::INTERNAL_SERVER_ERROR, message)
            }
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}

/// A JSON body. A bad one gets the same kind of error as everything else.
pub struct Body<T>(pub T);

impl<S: Send + Sync, T> FromRequest<S> for Body<T>
where
    Json<T>: FromRequest<S, Rejection = JsonRejection>,
{
    type Rejection = Response;

    async fn from_request(
        request: axum::extract::Request,
        state: &S,
    ) -> std::result::Result<Self, Response> {
        match Json::<T>::from_request(request, state).await {
            Ok(Json(body)) => Ok(Self(body)),
            Err(e) => {
                let status = match e.status() {
                    // Wrong JSON and a wrong field in good JSON are both a bad request.
                    StatusCode::UNPROCESSABLE_ENTITY => StatusCode::BAD_REQUEST,
                    other => other,
                };
                Err((status, Json(json!({ "error": e.body_text() }))).into_response())
            }
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
type Made<T> = Result<(StatusCode, Json<T>)>;

/// SQLite blocks, so it runs away from the threads that answer requests.
pub async fn run<T: Send + 'static>(
    store: Store,
    work: impl FnOnce(Store) -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(move || work(store))
        .await
        .map_err(|e| Error::Database(e.to_string()))?
}

async fn make<T: Serialize + Send + 'static>(
    store: Store,
    work: impl FnOnce(Store) -> Result<T> + Send + 'static,
) -> Made<T> {
    Ok((StatusCode::CREATED, Json(run(store, work).await?)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewReport {
    kind: Kind,
    title: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetNotice {
    notice: Notice,
    date: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetIncludes {
    includes: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CrossOut {
    crossed_out: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DropLine {
    dropped: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetSuggestion {
    /// `null` takes the suggestion away.
    suggestion: Option<Suggestion>,
}

async fn list_reports(
    State(s): State<Store>,
    Extension(user): Extension<User>,
) -> Result<Json<Vec<Summary>>> {
    Ok(Json(run(s, move |s| s.list_for(&user)).await?))
}

async fn create_report(
    State(s): State<Store>,
    Extension(user): Extension<User>,
    Body(new): Body<NewReport>,
) -> Made<Report> {
    let work = move |s: Store| s.create_for(&user, new.kind, &new.title, Who::User);
    make(s, work).await
}

async fn delete_report(State(s): State<Store>, Path(id): Path<String>) -> Result<StatusCode> {
    run(s, move |s| s.delete(&id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct At {
    at: Option<i64>,
}

async fn get_report(
    State(s): State<Store>,
    Path(id): Path<String>,
    q: std::result::Result<Query<At>, QueryRejection>,
) -> Result<Json<Report>> {
    let Query(q) = q.map_err(|e| Problem::Invalid(e.body_text()))?;
    let work = move |s: Store| match q.at {
        Some(n) => s.get_at(&id, n),
        None => s.get(&id),
    };
    Ok(Json(run(s, work).await?))
}

async fn save_run(State(s): State<Store>, Path(id): Path<String>) -> Result<Json<SavedRun>> {
    Ok(Json(run(s, move |s| s.save_run(&id)).await?))
}

async fn open_run(
    State(s): State<Store>,
    Extension(user): Extension<User>,
    Body(file): Body<SavedRun>,
) -> Made<Report> {
    make(s, move |s| s.open_run_for(&user, &file, Who::User)).await
}

async fn get_log(State(s): State<Store>, Path(id): Path<String>) -> Result<Json<Vec<Entry>>> {
    Ok(Json(run(s, move |s| s.log(&id)).await?))
}

async fn get_standing(
    State(s): State<Store>,
    Path(id): Path<String>,
) -> Result<Json<Vec<Standing>>> {
    Ok(Json(run(s, move |s| Ok(s.get(&id)?.judge())).await?))
}

async fn drop_line(
    State(s): State<Store>,
    Path((id, item)): Path<(String, String)>,
    Body(b): Body<DropLine>,
) -> Result<Json<Line>> {
    let work = move |s: Store| s.drop_line(&id, &item, b.dropped, Who::User);
    Ok(Json(run(s, work).await?))
}

async fn add_source(
    State(s): State<Store>,
    Path(id): Path<String>,
    Body(new): Body<NewSource>,
) -> Made<Source> {
    make(s, move |s| s.add_source(&id, new, Who::User)).await
}

async fn set_notice(
    State(s): State<Store>,
    Path((id, item)): Path<(String, String)>,
    Body(b): Body<SetNotice>,
) -> Result<Json<Source>> {
    let work = move |s: Store| s.set_notice(&id, &item, b.notice, b.date, Who::User);
    Ok(Json(run(s, work).await?))
}

async fn set_includes(
    State(s): State<Store>,
    Path((id, item)): Path<(String, String)>,
    Body(b): Body<SetIncludes>,
) -> Result<Json<Source>> {
    let work = move |s: Store| s.set_includes(&id, &item, b.includes, Who::User);
    Ok(Json(run(s, work).await?))
}

async fn cross_out(
    State(s): State<Store>,
    Path((id, item)): Path<(String, String)>,
    Body(b): Body<CrossOut>,
) -> Result<Json<Source>> {
    let work = move |s: Store| s.cross_out(&id, &item, b.crossed_out, Who::User);
    Ok(Json(run(s, work).await?))
}

async fn add_claim(
    State(s): State<Store>,
    Path(id): Path<String>,
    Body(new): Body<NewClaim>,
) -> Made<Claim> {
    make(s, move |s| s.add_claim(&id, new, Who::User)).await
}

async fn set_review(
    State(s): State<Store>,
    Path((id, item)): Path<(String, String)>,
    Body(review): Body<Review>,
) -> Result<Json<Claim>> {
    let work = move |s: Store| s.set_review(&id, &item, review, Who::User);
    Ok(Json(run(s, work).await?))
}

async fn add_line(
    State(s): State<Store>,
    Path(id): Path<String>,
    Body(new): Body<NewLine>,
) -> Made<Line> {
    make(s, move |s| s.add_line(&id, new, Who::User)).await
}

async fn set_links(
    State(s): State<Store>,
    Path((id, item)): Path<(String, String)>,
    Body(links): Body<Links>,
) -> Result<Json<Line>> {
    let work = move |s: Store| s.set_links(&id, &item, links, Who::User);
    Ok(Json(run(s, work).await?))
}

async fn suggest(
    State(s): State<Store>,
    Path((id, item)): Path<(String, String)>,
    Body(b): Body<SetSuggestion>,
) -> Result<Json<Line>> {
    let work = move |s: Store| s.suggest(&id, &item, b.suggestion, Who::User);
    Ok(Json(run(s, work).await?))
}
