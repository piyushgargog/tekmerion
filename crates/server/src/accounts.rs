//! Accounts and sign-in. A report belongs to one user, and nobody else can
//! tell that it exists.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use axum::extract::{RawPathParams, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tekmerion_core::Problem;
use tokio::sync::Semaphore;

use crate::store::{Error, Store};
use crate::{AppState, Body, Result, run};

const COOKIE: &str = "tekmerion_session";
const SESSION_SECONDS: i64 = 30 * 24 * 60 * 60;
const MAX_EMAIL: usize = 254;
const MIN_PASSWORD: usize = 10;
const MAX_PASSWORD: usize = 200;

/// Wrong passwords for one email before it has to wait.
const MAX_TRIES: u32 = 10;
const TRY_AGAIN_AFTER: Duration = Duration::from_secs(15 * 60);
/// One hash takes 19 MB, so only a few run at once.
const HASHES_AT_ONCE: usize = 4;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct User {
    #[serde(skip)]
    pub id: String,
    pub email: String,
}

impl Store {
    pub fn sign_up(&self, email: &str, password: &str) -> Result<User> {
        let email = tidy_email(email)?;
        let length = password.chars().count();
        if !(MIN_PASSWORD..=MAX_PASSWORD).contains(&length) {
            let why = format!("a password needs {MIN_PASSWORD} to {MAX_PASSWORD} characters");
            return Err(Problem::Invalid(why).into());
        }
        let hash = hash(password)?;
        self.write(|tx| {
            let taken: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM users WHERE email = ?1)",
                [&email],
                |r| r.get(0),
            )?;
            if taken {
                let why = "there is already an account with this email".to_string();
                return Err(Problem::Invalid(why).into());
            }
            let id = uuid::Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO users (id, email, password, created_at)
                 VALUES (?1, ?2, ?3, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))",
                params![id, email, hash],
            )?;
            Ok(User { id, email })
        })
    }

    /// `None` if the email or the password is wrong, without saying which.
    pub fn check_password(&self, email: &str, password: &str) -> Result<Option<User>> {
        // As slow for an unknown email as for a known one, so the time it takes
        // doesn't show who has an account.
        static NOBODY: LazyLock<Option<String>> = LazyLock::new(|| hash("nobody").ok());

        let email = email.trim().to_lowercase();
        let found: Option<(String, String)> = self
            .db()
            .query_row(
                "SELECT id, password FROM users WHERE email = ?1",
                [&email],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let saved = found.as_ref().map(|(_, hash)| hash).or(NOBODY.as_ref());
        let right = saved
            .and_then(|hash| PasswordHash::new(hash).ok())
            .is_some_and(|hash| {
                Argon2::default()
                    .verify_password(password.as_bytes(), &hash)
                    .is_ok()
            });
        Ok(found.filter(|_| right).map(|(id, _)| User { id, email }))
    }

    /// Returns the secret for the cookie. Only its hash is saved, so the file
    /// alone doesn't let anyone in.
    pub fn start_session(&self, user: &User) -> Result<String> {
        let secret = secret_key()?;
        self.write(|tx| {
            tx.execute("DELETE FROM sessions WHERE expires_at <= unixepoch()", [])?;
            tx.execute(
                "INSERT INTO sessions (secret, user_id, expires_at)
                 VALUES (?1, ?2, unixepoch() + ?3)",
                params![hex(&Sha256::digest(&secret)), user.id, SESSION_SECONDS],
            )?;
            Ok(())
        })?;
        Ok(secret)
    }

    pub fn session_user(&self, secret: &str) -> Result<Option<User>> {
        let user = self
            .db()
            .query_row(
                "SELECT users.id, email FROM sessions JOIN users ON users.id = user_id
                 WHERE secret = ?1 AND expires_at > unixepoch()",
                [hex(&Sha256::digest(secret))],
                |r| {
                    Ok(User {
                        id: r.get(0)?,
                        email: r.get(1)?,
                    })
                },
            )
            .optional()?;
        Ok(user)
    }

    pub fn end_session(&self, secret: &str) -> Result<()> {
        self.write(|tx| {
            tx.execute(
                "DELETE FROM sessions WHERE secret = ?1",
                [hex(&Sha256::digest(secret))],
            )?;
            Ok(())
        })
    }
}

/// Too long to guess.
pub(crate) fn secret_key() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| Error::Database(e.to_string()))?;
    Ok(hex(&bytes))
}

fn tidy_email(email: &str) -> Result<String> {
    let email = email.trim().to_lowercase();
    let whole = email
        .split_once('@')
        .is_some_and(|(name, place)| !name.is_empty() && !place.is_empty() && !place.contains('@'));
    if !whole || email.chars().count() > MAX_EMAIL || email.contains(char::is_whitespace) {
        return Err(Problem::Invalid("that is not an email address".to_string()).into());
    }
    Ok(email)
}

fn hash(password: &str) -> Result<String> {
    let made: PasswordHash = Argon2::default()
        .hash_password(password.as_bytes())
        .map_err(|e| Error::Database(e.to_string()))?;
    Ok(made.to_string())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Slows down password guessing. Kept in memory, so a restart forgets it.
pub(crate) struct Guard {
    tries: Mutex<HashMap<String, (u32, Instant)>>,
    hashes: Semaphore,
}

impl Guard {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            tries: Mutex::default(),
            hashes: Semaphore::new(HASHES_AT_ONCE),
        })
    }

    /// Counts a try before it is checked, so many at once are counted too.
    fn count(&self, email: &str) -> Result<()> {
        let mut tries = self.tries.lock().unwrap_or_else(|e| e.into_inner());
        tries.retain(|_, (_, first)| first.elapsed() < TRY_AGAIN_AFTER);
        let (count, _) = tries
            .entry(email.to_string())
            .or_insert((0, Instant::now()));
        if *count >= MAX_TRIES {
            return Err(Error::TooManyTries);
        }
        *count += 1;
        Ok(())
    }

    fn forget(&self, email: &str) {
        let mut tries = self.tries.lock().unwrap_or_else(|e| e.into_inner());
        tries.remove(email);
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SignIn {
    email: String,
    password: String,
}

pub(crate) async fn sign_up(
    State(app): State<AppState>,
    Body(new): Body<SignIn>,
) -> Result<Response> {
    let _turn = app.guard.hashes.acquire().await;
    let work = move |s: Store| {
        let user = s.sign_up(&new.email, &new.password)?;
        let secret = s.start_session(&user)?;
        Ok((user, secret))
    };
    let (user, secret) = run(app.store, work).await?;
    let cookie = cookie(&secret, SESSION_SECONDS, app.https);
    Ok((StatusCode::CREATED, cookie, Json(user)).into_response())
}

pub(crate) async fn sign_in(
    State(app): State<AppState>,
    Body(who): Body<SignIn>,
) -> Result<Response> {
    let email = who.email.trim().to_lowercase();
    // Nobody has an account with these, so there is nothing to count or check.
    if email.chars().count() > MAX_EMAIL || who.password.chars().count() > MAX_PASSWORD {
        return Err(Error::WrongPassword);
    }
    app.guard.count(&email)?;
    let _turn = app.guard.hashes.acquire().await;
    let work = move |s: Store| {
        let user = s.check_password(&who.email, &who.password)?;
        let user = user.ok_or(Error::WrongPassword)?;
        let secret = s.start_session(&user)?;
        Ok((user, secret))
    };
    let (user, secret) = run(app.store, work).await?;
    app.guard.forget(&email);
    let cookie = cookie(&secret, SESSION_SECONDS, app.https);
    Ok((cookie, Json(user)).into_response())
}

pub(crate) async fn who_am_i(Extension(user): Extension<User>) -> Json<User> {
    Json(user)
}

pub(crate) async fn sign_out(State(app): State<AppState>, headers: HeaderMap) -> Result<Response> {
    if let Some(secret) = secret(&headers) {
        run(app.store, move |s| s.end_session(&secret)).await?;
    }
    Ok((StatusCode::NO_CONTENT, cookie("", 0, app.https)).into_response())
}

/// Lets a request through only with a session, and to a report only if it is
/// the user's own. Someone else's looks the same as one that doesn't exist.
pub(crate) async fn signed_in(
    State(app): State<AppState>,
    path: RawPathParams,
    mut request: Request,
    next: Next,
) -> Result<Response> {
    let secret = secret(request.headers()).ok_or(Error::NotSignedIn)?;
    let report = path
        .iter()
        .find(|(name, _)| *name == "report")
        .map(|(_, id)| id.to_string());
    let user = run(app.store, move |s| {
        let user = s.session_user(&secret)?.ok_or(Error::NotSignedIn)?;
        if let Some(id) = report
            && !s.owns(&user, &id)?
        {
            return Err(Problem::NotFound(format!("report {id}")).into());
        }
        Ok(user)
    })
    .await?;
    request.extensions_mut().insert(user);
    Ok(next.run(request).await)
}

fn secret(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == COOKIE)
        .map(|(_, secret)| secret.to_string())
}

/// Scripts can't read it, and other sites can't send it with a change.
fn cookie(secret: &str, seconds: i64, https: bool) -> [(header::HeaderName, String); 1] {
    let secure = if https { "; Secure" } else { "" };
    let value =
        format!("{COOKIE}={secret}; Path=/; HttpOnly; SameSite=Lax; Max-Age={seconds}{secure}");
    [(header::SET_COOKIE, value)]
}
