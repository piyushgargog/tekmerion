use std::path::{Path, PathBuf};
use std::sync::Arc;

use agents::{Http, Keys, Tier, setting};
use app::{Alerts, Jobs, Limits, Post, Setup, Smtp, back_up_daily, check_papers_daily, router};
use search::Web;
use server::{Store, restore};
use tokio::process::{Child, Command};

type Failed = Box<dyn std::error::Error>;

#[tokio::main]
async fn main() -> Result<(), Failed> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (web, backup) = match args[..] {
        [] => (false, None),
        ["--web"] => (true, None),
        ["--restore", file] => (false, Some(PathBuf::from(file))),
        _ => return Err("the options are --web, or --restore and a backup file".into()),
    };
    let var = |name: &str, or: &str| setting(name).unwrap_or_else(|| or.to_string());
    // Only this computer can reach it.
    let address = var("TEKMERION_ADDR", "127.0.0.1:4000");
    let file = var("TEKMERION_DB", "tekmerion.db");

    let https = var("TEKMERION_HTTPS", "") == "1";

    // First of all, because it fails if the program is running already.
    let listener = tokio::net::TcpListener::bind(&address)
        .await
        .map_err(|e| format!("cannot use {address}: {e}"))?;
    if let Some(backup) = backup {
        let kept = restore(&backup, Path::new(&file))?;
        println!("{file} is now the backup {}", backup.display());
        if let Some(kept) = kept {
            println!("What was there is in {}", kept.display());
        }
        return Ok(());
    }
    // The backend goes first, because it makes the table for the runs.
    let store = Store::open(&file)?;
    let runs = agents::Store::open(&file)?;
    let alerts = Arc::new(Alerts::new(setting("TEKMERION_ALERT_URL")));
    let usual = Limits::default();
    let setup = Setup {
        ai: Http::default(),
        keys: Keys::from_env(),
        web: Web::new()?,
        openalex_key: setting("OPENALEX_API_KEY"),
        writer: match var("TEKMERION_WRITER", "lite").as_str() {
            "lite" => Tier::Lite,
            "flash" => Tier::Flash,
            other => return Err(format!("TEKMERION_WRITER is lite or flash, not {other}").into()),
        },
        limits: Limits {
            report: var("TEKMERION_REPORT_TOKENS", &usual.report.to_string()).parse()?,
            day: var("TEKMERION_DAY_TOKENS", &usual.day.to_string()).parse()?,
        },
        private_ai: var("TEKMERION_PRIVATE_AI", "") == "1",
        alerts: alerts.clone(),
    };
    let jobs = Jobs::new(store.clone(), runs, setup);
    println!("Backend: http://{address}, saving to {file}");
    // Only now, so a second copy of the program doesn't do the work twice.
    match jobs.recover()? {
        0 => {}
        left => println!("Carrying on with {left} unfinished runs"),
    }

    let folder = PathBuf::from(var("TEKMERION_BACKUPS", "backups"));
    tokio::spawn(back_up_daily(store.clone(), folder, alerts.clone()));

    let post = match setting("TEKMERION_SMTP") {
        None => None,
        Some(smtp) => {
            let need = |name| setting(name).ok_or(format!("TEKMERION_SMTP also needs {name}"));
            Some(Post {
                mail: Smtp::new(&smtp, &need("TEKMERION_MAIL_FROM")?)?,
                site: need("TEKMERION_URL")?.trim_end_matches('/').to_string(),
            })
        }
    };
    tokio::spawn(check_papers_daily(jobs.clone(), post, alerts.clone()));

    let backend = axum::serve(listener, router(store, https, jobs)).with_graceful_shutdown(async {
        let _ = tokio::signal::ctrl_c().await;
    });
    if !web {
        return Ok(backend.await?);
    }
    let mut website = start_website(&address).await?;
    tokio::select! {
        done = backend => Ok(done?),
        ended = website.wait() => Err(format!("the website stopped: {}", ended?).into()),
    }
}

/// Starts the website in `web/`, and installs its packages the first time.
async fn start_website(address: &str) -> Result<Child, Failed> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web");
    if !folder.join("package.json").exists() {
        return Err("there is no website in web/ yet. Use `cargo run -p app`".into());
    }
    let npm = || {
        let mut command = Command::new(if cfg!(windows) { "npm.cmd" } else { "npm" });
        command.current_dir(&folder).kill_on_drop(true);
        command
    };
    let no_npm = |e| format!("cannot start npm: {e}. Install Node.js from https://nodejs.org");
    if !folder.join("node_modules").exists() {
        println!("Installing the website's packages, this one time");
        let done = npm().arg("ci").status().await.map_err(no_npm)?;
        if !done.success() {
            return Err("npm ci failed".into());
        }
    }
    // The website sends /api on to this address.
    let backend = format!("http://{address}");
    let mut dev = npm();
    // Next.js would let in everyone on the same Wi-Fi.
    dev.args(["run", "dev", "--", "--hostname", "127.0.0.1"])
        .env("TEKMERION_BACKEND", backend);
    Ok(dev.spawn().map_err(no_npm)?)
}
