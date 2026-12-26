//! `cargo run -p agents --example plan -- "your question"`
//! Makes a plan, asks you to approve it, and saves the run in `runs.db`.

use std::io::Write;

use agents::{Http, Keys, Models, Run, Store, plan};

#[tokio::main]
async fn main() -> Result<(), agents::Error> {
    let question = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    if question.is_empty() {
        println!("Usage: cargo run -p agents --example plan -- \"your question\"");
        return Ok(());
    }
    let models = Models::new(Http::default(), Keys::from_env());
    let parts = plan(&models, &question).await?;
    for (n, part) in parts.iter().enumerate() {
        println!("{}. {part}", n + 1);
    }

    print!("Approve this plan? [y/N] ");
    let mut answer = String::new();
    let _ = std::io::stdout().flush();
    let _ = std::io::stdin().read_line(&mut answer);

    let mut run = Run::new("demo", question, parts.clone());
    if answer.trim().eq_ignore_ascii_case("y") {
        run.approve(parts);
    }
    Store::open("runs.db")?.save(&run)?;
    println!("Saved. State: {:?}", run.state);
    Ok(())
}
