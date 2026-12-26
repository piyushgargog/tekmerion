//! `cargo run -p agents --example report`
//! The whole loop with real models, then into the claim record, where one source
//! is crossed out. The sources and quotes are MADE UP, because search (#10, #12)
//! is not built yet.

use agents::*;
use server::{Store as Record, Who};

struct MadeUp;

impl Search for MadeUp {
    async fn find(&self, _: &[String]) -> Result<(Vec<Source>, Vec<Claim>), Error> {
        let rows = [
            (
                "c1",
                "Practice tests improve recall.",
                "Students who took practice tests recalled more a week later.",
            ),
            (
                "c2",
                "Spacing study sessions helps memory.",
                "Spread-out sessions led to higher scores than one long session.",
            ),
            (
                "c3",
                "Music always improves study.",
                "A few students said they liked music while studying.",
            ),
        ];
        let sources = rows
            .iter()
            .map(|r| Source {
                id: format!("made-up-{}", r.0),
                title: format!("Made-up source {}", r.0),
                retracted: false,
                ..Source::default()
            })
            .collect();
        let claims = rows
            .iter()
            .map(|r| Claim {
                id: r.0.into(),
                text: r.1.into(),
                quote: r.2.into(),
                source_id: format!("made-up-{}", r.0),
                review: None,
            })
            .collect();
        Ok((sources, claims))
    }
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    let team = Team {
        models: Models::new(Http::default(), Keys::from_env()).into(),
        search: MadeUp,
        writer: Tier::Lite,
    };
    let question = "What study habits help students remember?";
    let mut run = Run::new("sample", question, vec![question.into()]);
    run.approve(run.plan.clone());
    advance(&mut run, &team, &Store::in_memory()?).await?;

    println!("State: {:?}", run.state);
    for c in &run.claims {
        println!("{}: {:?}", c.id, c.review.as_ref().map(|r| r.verdict));
    }
    for l in &run.lines {
        println!(
            "{} {} {:?} rests on {:?}",
            l.id, l.text, l.claims, l.rests_on
        );
    }

    let record = Record::in_memory().map_err(|e| Error::Store(e.to_string()))?;
    let id = publish(&run, &record)?;
    let saved = record.get(&id).map_err(|e| Error::Store(e.to_string()))?;
    let Some(first) = saved.lines.first().and_then(|l| l.claims.first()) else {
        return Ok(());
    };
    let source = &saved
        .claims
        .iter()
        .find(|c| &c.id == first)
        .unwrap()
        .source_id;
    record
        .cross_out(&id, source, true, Who::User)
        .map_err(|e| Error::Store(e.to_string()))?;
    let suggested = suggest_repairs(&team.models, Tier::Lite, &record, &id).await?;

    let after = record.get(&id).map_err(|e| Error::Store(e.to_string()))?;
    println!("\nCrossed out {source}. Suggestions saved: {suggested}");
    for (now, l) in after.judge().iter().zip(&after.lines) {
        println!("{} {:?}: {}", l.id, now.state, l.text);
        if let Some(new) = &l.suggestion {
            println!("   suggested: {} {:?}", new.text, new.claims);
        }
    }
    Ok(())
}
