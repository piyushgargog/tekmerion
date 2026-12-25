//! Real calls: `cargo run -p agents --example ping`, from the repo root.

use agents::{Http, Keys, Models, Tier};
use serde_json::json;

#[tokio::main]
async fn main() {
    let models = Models::new(Http::default(), Keys::from_env());

    match models
        .generate(Tier::Lite, None, "Reply with the single word: ready")
        .await
    {
        Ok(text) => println!("Gemini: {text}"),
        Err(e) => println!("Gemini failed: {e}"),
    }

    let items = [
        json!({ "claim": "Water boils at 100 C at sea level.",
                "quote": "At sea level, water boils at 100 degrees Celsius." }),
        json!({ "claim": "The drug cured every patient.",
                "quote": "Some patients reported mild improvement." }),
    ];
    let instruction = "Does the quote support the claim? Answer yes or no.";
    let mut answers = vec![None; items.len()];
    match models.check_many(instruction, &items, &mut answers).await {
        Ok(()) => println!("Groq: {answers:?}"),
        Err(e) => println!("Groq failed: {e}"),
    }
}
