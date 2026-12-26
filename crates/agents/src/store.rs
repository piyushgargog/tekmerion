//! Saves runs in SQLite.

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension};

use crate::Error;
use crate::run::Run;

pub struct Store(Mutex<Connection>);

impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        Self::setup(Connection::open(path).map_err(failed)?)
    }

    pub fn in_memory() -> Result<Self, Error> {
        Self::setup(Connection::open_in_memory().map_err(failed)?)
    }

    fn setup(db: Connection) -> Result<Self, Error> {
        db.execute_batch(
            // A run holds the user's text, so what is replaced is overwritten too.
            "PRAGMA secure_delete = ON;
             CREATE TABLE IF NOT EXISTS runs (id TEXT PRIMARY KEY, data TEXT NOT NULL)",
        )
        .map_err(failed)?;
        Ok(Self(Mutex::new(db)))
    }

    pub fn save(&self, run: &Run) -> Result<(), Error> {
        let data = serde_json::to_string(run).map_err(failed)?;
        self.db()
            .execute(
                "INSERT INTO runs (id, data) VALUES (?1, ?2)
                 ON CONFLICT (id) DO UPDATE SET data = ?2",
                (&run.id, data),
            )
            .map_err(failed)?;
        Ok(())
    }

    pub fn load(&self, id: &str) -> Result<Option<Run>, Error> {
        let data: Option<String> = self
            .db()
            .query_row("SELECT data FROM runs WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()
            .map_err(failed)?;
        data.map(|d| serde_json::from_str(&d).map_err(failed))
            .transpose()
    }

    fn db(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn failed(error: impl std::fmt::Display) -> Error {
    Error::Store(error.to_string())
}
