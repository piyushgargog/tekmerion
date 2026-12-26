use std::path::Path;

use server::{Store, app};
use tokio::process::{Child, Command};

type Failed = Box<dyn std::error::Error>;

#[tokio::main]
async fn main() -> Result<(), Failed> {
    let web = match std::env::args().nth(1).as_deref() {
        None => false,
        Some("--web") => true,
        Some(other) => return Err(format!("unknown option {other}. The only one is --web").into()),
    };
    let var = |name: &str, or: &str| std::env::var(name).unwrap_or_else(|_| or.to_string());
    // Only this computer can reach it.
    let address = var("TEKMERION_ADDR", "127.0.0.1:4000");
    let file = var("TEKMERION_DB", "tekmerion.db");

    let https = var("TEKMERION_HTTPS", "") == "1";

    let store = Store::open(&file)?;
    let listener = tokio::net::TcpListener::bind(&address)
        .await
        .map_err(|e| format!("cannot use {address}: {e}"))?;
    println!("Backend: http://{address}, saving to {file}");

    let backend = axum::serve(listener, app(store, https)).with_graceful_shutdown(async {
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
        return Err("there is no website in web/ yet. Use `cargo run -p server`".into());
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
