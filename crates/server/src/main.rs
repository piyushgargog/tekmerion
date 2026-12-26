use server::{Store, app};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let var = |name: &str, or: &str| std::env::var(name).unwrap_or_else(|_| or.to_string());
    // Only this computer can reach it. There are no accounts yet (#37).
    let address = var("TEKMERION_ADDR", "127.0.0.1:4000");
    let file = var("TEKMERION_DB", "tekmerion.db");

    let store = Store::open(&file)?;
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("http://{address}, saving to {file}");
    axum::serve(listener, app(store))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
