//! The list of work the agents do, and what it cost. `crates/app` does the work.

use rusqlite::{OptionalExtension, Row, Transaction, params};
use serde::{Deserialize, Serialize};
use tekmerion_core::Problem;

use crate::Result;
use crate::accounts::User;
use crate::store::{Store, now, unword, word};

const MAX_QUESTION: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    /// Writes a report from a question.
    Report,
    /// Finds new proof for the fallen lines of a report.
    Repair,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Queued,
    Working,
    NeedsUser,
    /// A limit or a missing key stopped it. It can carry on later.
    Paused,
    Failed,
    Done,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Job {
    pub id: String,
    pub kind: JobKind,
    pub state: JobState,
    pub title: String,
    pub message: Option<String>,
    /// The report it wrote, or the one it repairs.
    pub report: Option<String>,
    pub tokens: i64,
    pub created_at: String,
}

const COLUMNS: &str = "id, kind, state, title, message, report_id, tokens, created_at";

fn job(r: &Row) -> rusqlite::Result<Job> {
    Ok(Job {
        id: r.get(0)?,
        kind: unword(r, 1)?,
        state: unword(r, 2)?,
        title: r.get(3)?,
        message: r.get(4)?,
        report: r.get(5)?,
        tokens: r.get(6)?,
        created_at: r.get(7)?,
    })
}

impl Store {
    /// A user has one job going at a time, so nobody fills the queue.
    pub fn start_job(
        &self,
        owner: &User,
        kind: JobKind,
        title: &str,
        report: Option<&str>,
    ) -> Result<Job> {
        let title = title.trim();
        if title.is_empty() || title.chars().count() > MAX_QUESTION {
            let why = format!("a question needs 1 to {MAX_QUESTION} characters");
            return Err(Problem::Invalid(why).into());
        }
        self.write(|tx| {
            nothing_going(tx, &owner.id)?;
            let new = Job {
                id: uuid::Uuid::new_v4().to_string(),
                kind,
                state: JobState::Queued,
                title: title.to_string(),
                message: None,
                report: report.map(str::to_string),
                tokens: 0,
                created_at: now(tx)?,
            };
            tx.execute(
                "INSERT INTO jobs (id, owner, kind, state, title, report_id, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    new.id,
                    owner.id,
                    word(&kind)?,
                    word(&new.state)?,
                    new.title,
                    new.report,
                    new.created_at
                ],
            )?;
            Ok(new)
        })
    }

    pub fn job(&self, id: &str) -> Result<Job> {
        let sql = format!("SELECT {COLUMNS} FROM jobs WHERE id = ?1");
        let found = self.db().query_row(&sql, [id], job).optional()?;
        found.ok_or_else(|| missing(id))
    }

    /// Someone else's job looks the same as one that doesn't exist.
    pub fn job_for(&self, owner: &User, id: &str) -> Result<Job> {
        let sql = format!("SELECT {COLUMNS} FROM jobs WHERE id = ?1 AND owner = ?2");
        let found = self.db().query_row(&sql, [id, &owner.id], job).optional()?;
        found.ok_or_else(|| missing(id))
    }

    /// Newest first.
    pub fn jobs_for(&self, owner: &User) -> Result<Vec<Job>> {
        let sql = format!("SELECT {COLUMNS} FROM jobs WHERE owner = ?1 ORDER BY rowid DESC");
        let db = self.db();
        let mut query = db.prepare(&sql)?;
        let rows = query.query_map([&owner.id], job)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn job_owner(&self, id: &str) -> Result<User> {
        let found = self
            .db()
            .query_row(
                "SELECT users.id, email FROM jobs JOIN users ON users.id = owner
                 WHERE jobs.id = ?1",
                [id],
                |r| {
                    Ok(User {
                        id: r.get(0)?,
                        email: r.get(1)?,
                    })
                },
            )
            .optional()?;
        found.ok_or_else(|| missing(id))
    }

    /// Puts a job that stopped back in the queue. Answers `false` if it is
    /// going already, so two clicks don't start it twice.
    pub fn queue_job(&self, owner: &User, id: &str) -> Result<bool> {
        self.write(|tx| {
            let state = tx
                .query_row(
                    "SELECT state FROM jobs WHERE id = ?1 AND owner = ?2",
                    [id, &owner.id],
                    |r| unword::<JobState>(r, 0),
                )
                .optional()?
                .ok_or_else(|| missing(id))?;
            if matches!(state, JobState::Queued | JobState::Working) {
                return Ok(false);
            }
            nothing_going(tx, &owner.id)?;
            set_state(tx, id, JobState::Queued, None)?;
            Ok(true)
        })
    }

    /// Does nothing if the job was deleted in the meantime.
    pub fn set_job(&self, id: &str, state: JobState, message: Option<&str>) -> Result<()> {
        self.write(|tx| set_state(tx, id, state, message))
    }

    pub fn finish_job(&self, id: &str, report: &str, message: Option<&str>) -> Result<()> {
        self.write(|tx| {
            tx.execute("UPDATE jobs SET report_id = ?2 WHERE id = ?1", [id, report])?;
            set_state(tx, id, JobState::Done, message)
        })
    }

    /// Jobs that were going when the program stopped. Oldest first.
    pub fn unfinished_jobs(&self) -> Result<Vec<Job>> {
        let sql = format!(
            "SELECT {COLUMNS} FROM jobs WHERE state IN ('queued', 'working') ORDER BY rowid"
        );
        let db = self.db();
        let mut query = db.prepare(&sql)?;
        let rows = query.query_map([], job)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Deletes the job and everything the agents saved for it. A report it
    /// wrote stays.
    pub fn delete_job(&self, owner: &User, id: &str) -> Result<()> {
        self.write(|tx| {
            let sql = "DELETE FROM jobs WHERE id = ?1 AND owner = ?2";
            match tx.execute(sql, [id, &owner.id])? {
                0 => Err(missing(id)),
                _ => Ok(()),
            }
        })?;
        self.empty_wal()
    }

    pub fn spend(&self, job: &str, tokens: u64) -> Result<()> {
        let tokens = i64::try_from(tokens).unwrap_or(i64::MAX / 2);
        self.write(|tx| {
            tx.execute(
                "UPDATE jobs SET tokens = tokens + ?2 WHERE id = ?1",
                params![job, tokens],
            )?;
            tx.execute(
                "INSERT INTO spending (day, tokens) VALUES (date('now'), ?1)
                 ON CONFLICT (day) DO UPDATE SET tokens = tokens + ?1",
                [tokens],
            )?;
            Ok(())
        })
    }

    /// Tokens used for the report this job works on, by all its jobs, and
    /// tokens used today by everyone.
    pub fn spent(&self, job: &str) -> Result<(i64, i64)> {
        Ok(self.db().query_row(
            "SELECT
                (SELECT coalesce(sum(tokens), 0) FROM jobs WHERE id = ?1
                    OR report_id = (SELECT report_id FROM jobs WHERE id = ?1)),
                (SELECT coalesce(sum(tokens), 0) FROM spending WHERE day = date('now'))",
            [job],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    }
}

fn nothing_going(tx: &Transaction, owner: &str) -> Result<()> {
    let going: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM jobs WHERE owner = ?1 AND state IN ('queued', 'working'))",
        [owner],
        |r| r.get(0),
    )?;
    if going {
        let why = "the agents are still working on something else for you".to_string();
        return Err(Problem::Invalid(why).into());
    }
    Ok(())
}

fn set_state(tx: &Transaction, id: &str, state: JobState, message: Option<&str>) -> Result<()> {
    tx.execute(
        "UPDATE jobs SET state = ?2, message = ?3 WHERE id = ?1",
        params![id, word(&state)?, message],
    )?;
    Ok(())
}

fn missing(id: &str) -> crate::Error {
    Problem::NotFound(format!("run {id}")).into()
}
