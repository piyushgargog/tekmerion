//! Retractions found after a report was made, and who still has to hear.

use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use tekmerion_core::{Kind, Notice, State};

use crate::Result;
use crate::accounts::{User, secret_key};
use crate::store::{Item, Store, Who, json, load, log, now, unword};

/// One source of one report to look up again.
#[derive(Clone, Debug, PartialEq)]
pub struct Watched {
    pub report: String,
    pub source: String,
    pub doi: String,
    pub notice: Notice,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct News {
    pub report: String,
    pub report_title: String,
    pub source: String,
    pub source_title: String,
    /// The lines that no longer stand because of it.
    pub lines: Vec<String>,
    pub found_at: String,
}

/// What one user still has to hear.
#[derive(Debug)]
pub struct Letter {
    pub to: User,
    /// Turns the emails off.
    pub key: String,
    pub items: Vec<LetterItem>,
}

#[derive(Debug)]
pub struct LetterItem {
    pub kind: Kind,
    pub news: News,
    /// The words of those lines.
    pub texts: Vec<String>,
}

const NEWS: &str = "SELECT report_id, reports.title, source_id, sources.title, lines, found_at
     FROM news
     JOIN reports ON reports.id = report_id
     JOIN sources USING (report_id)";

fn news(r: &rusqlite::Row) -> rusqlite::Result<News> {
    Ok(News {
        report: r.get(0)?,
        report_title: r.get(1)?,
        source: r.get(2)?,
        source_title: r.get(3)?,
        lines: json(r, 4)?,
        found_at: r.get(5)?,
    })
}

impl Store {
    /// Every source with a DOI in a report that belongs to someone. A saved run
    /// is a copy of the past, so it stays as it was.
    pub fn watched(&self) -> Result<Vec<Watched>> {
        let db = self.db();
        let mut query = db.prepare(
            "SELECT report_id, sources.id, doi, notice FROM sources
             JOIN reports ON reports.id = report_id
             WHERE doi IS NOT NULL AND owner IS NOT NULL AND saved_run IS NULL
             ORDER BY doi",
        )?;
        let rows = query.query_map([], |r| {
            Ok(Watched {
                report: r.get(0)?,
                source: r.get(1)?,
                doi: r.get(2)?,
                notice: unword(r, 3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Saves what a later check found. For a retraction it also notes which
    /// lines that changed, in the same step, so the news can't get lost.
    pub fn recheck(&self, report: &str, source: &str, notice: Notice, who: Who) -> Result<()> {
        self.write(|tx| {
            let mut loaded = load(tx, report)?;
            let before = loaded.judge();
            let item = loaded.set_notice(source, notice, None)?;
            item.save(tx, report)?;
            log(tx, report, who, "source_checked", source, &item)?;
            if notice != Notice::Retracted {
                return Ok(());
            }
            let changed: Vec<String> = loaded
                .judge()
                .into_iter()
                .zip(before)
                .filter(|(now, then)| now.state != then.state && now.state != State::Stands)
                .map(|(now, _)| now.line)
                .collect();
            tx.execute(
                "INSERT INTO news (report_id, source_id, lines, found_at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT DO NOTHING",
                params![report, source, serde_json::to_string(&changed)?, now(tx)?],
            )?;
            Ok(())
        })
    }

    /// Newest first.
    pub fn news_for(&self, user: &User) -> Result<Vec<News>> {
        let sql =
            format!("{NEWS} WHERE sources.id = source_id AND owner = ?1 ORDER BY news.rowid DESC");
        let db = self.db();
        let mut query = db.prepare(&sql)?;
        let rows = query.query_map([&user.id], news)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// One letter for each user with news that was not mailed. Whoever turned
    /// the emails off gets none.
    pub fn letters(&self) -> Result<Vec<Letter>> {
        let users: Vec<User> = {
            let db = self.db();
            let mut query = db.prepare(
                "SELECT DISTINCT users.id, email FROM news
                 JOIN reports ON reports.id = report_id
                 JOIN users ON users.id = owner
                 WHERE mailed = 0 AND mail = 1",
            )?;
            let rows = query.query_map([], |r| {
                Ok(User {
                    id: r.get(0)?,
                    email: r.get(1)?,
                })
            })?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        users.into_iter().map(|to| self.letter(to)).collect()
    }

    fn letter(&self, to: User) -> Result<Letter> {
        let sql = format!(
            "{NEWS} WHERE sources.id = source_id AND owner = ?1 AND mailed = 0 ORDER BY news.rowid"
        );
        self.write(|tx| {
            tx.execute(
                "UPDATE users SET mail_key = ?2 WHERE id = ?1 AND mail_key IS NULL",
                [&to.id, &secret_key()?],
            )?;
            let sql_key = "SELECT mail_key FROM users WHERE id = ?1";
            let key = tx.query_row(sql_key, [&to.id], |r| r.get(0))?;
            let mut query = tx.prepare(&sql)?;
            let found: Vec<News> = query
                .query_map([&to.id], news)?
                .collect::<rusqlite::Result<_>>()?;
            let mut items = Vec::new();
            for news in found {
                let report = load(tx, &news.report)?;
                let texts = report
                    .lines
                    .iter()
                    .filter(|l| news.lines.contains(&l.id))
                    .map(|l| l.text.clone())
                    .collect();
                items.push(LetterItem {
                    kind: report.kind,
                    news,
                    texts,
                });
            }
            Ok(Letter { to, key, items })
        })
    }

    pub fn mailed(&self, letter: &Letter) -> Result<()> {
        self.write(|tx| {
            for item in &letter.items {
                tx.execute(
                    "UPDATE news SET mailed = 1 WHERE report_id = ?1 AND source_id = ?2",
                    [&item.news.report, &item.news.source],
                )?;
            }
            Ok(())
        })
    }

    pub fn wants_mail(&self, user: &User) -> Result<bool> {
        let sql = "SELECT mail FROM users WHERE id = ?1";
        Ok(self.db().query_row(sql, [&user.id], |r| r.get(0))?)
    }

    /// What came up while they were off is not mailed later. It is still in the
    /// list on the website.
    pub fn set_mail(&self, user: &User, on: bool) -> Result<()> {
        self.write(|tx| {
            tx.execute(
                "UPDATE news SET mailed = 1
                 WHERE report_id IN (SELECT id FROM reports WHERE owner = ?1)
                 AND (SELECT mail FROM users WHERE id = ?1) = 0",
                [&user.id],
            )?;
            tx.execute(
                "UPDATE users SET mail = ?2 WHERE id = ?1",
                params![user.id, on],
            )?;
            Ok(())
        })
    }

    /// With the key from an email. Answers `false` for a wrong key.
    pub fn mail_off(&self, key: &str) -> Result<bool> {
        let user = self
            .db()
            .query_row(
                "SELECT id, email FROM users WHERE mail_key = ?1",
                [key],
                |r| {
                    Ok(User {
                        id: r.get(0)?,
                        email: r.get(1)?,
                    })
                },
            )
            .optional()?;
        match user {
            Some(user) => self.set_mail(&user, false).map(|()| true),
            None => Ok(false),
        }
    }

    /// Whether a daily job still has to be done today.
    pub fn due(&self, chore: &str) -> Result<bool> {
        Ok(self.db().query_row(
            "SELECT NOT EXISTS (SELECT 1 FROM chores WHERE name = ?1 AND day = date('now'))",
            [chore],
            |r| r.get(0),
        )?)
    }

    pub fn done_today(&self, chore: &str) -> Result<()> {
        self.write(|tx| {
            tx.execute(
                "INSERT INTO chores (name, day) VALUES (?1, date('now'))
                 ON CONFLICT (name) DO UPDATE SET day = date('now')",
                [chore],
            )?;
            Ok(())
        })
    }

    /// Makes every daily job due again.
    pub fn forget_chores(&self) -> Result<()> {
        self.write(|tx| {
            tx.execute("DELETE FROM chores", [])?;
            Ok(())
        })
    }
}
