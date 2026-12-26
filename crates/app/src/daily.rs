//! Work that happens once a day.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use server::{Store, run as blocking};

use crate::alerts::Alerts;

/// It looks every hour if today's is there, so a restart or a computer that
/// slept doesn't skip a day.
const LOOK_EVERY: Duration = Duration::from_secs(60 * 60);

pub async fn back_up_daily(store: Store, folder: PathBuf, alerts: Arc<Alerts>) {
    loop {
        let to = folder.clone();
        match blocking(store.clone(), move |s| s.back_up(&to)).await {
            Ok(Some(file)) => println!("Backup: {}", file.display()),
            Ok(None) => {}
            Err(e) => {
                eprintln!("{e}");
                alerts.send("the daily backup failed", "backup");
            }
        }
        tokio::time::sleep(LOOK_EVERY).await;
    }
}
