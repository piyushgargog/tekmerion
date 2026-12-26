#[allow(dead_code)]
mod common;
use agents::{Keys, Models, Reply, Search, Transport};
use common::Fake;
use search::{Discovery, Researcher, Text};
use serde_json::Value;
use std::sync::Arc;

struct NoModel;
impl Transport for NoModel {
    async fn post(&self, _: &str, _: &[(&str, String)], _: &Value) -> Result<Reply, String> {
        panic!("asked a model")
    }
}

// Wrong number: the paper says 1.5% and 3.5.
#[test]
fn a_quote_cannot_start_or_end_inside_a_number() {
    let text = Text::new(
        "In all, 1.5% of the students failed the exam and 1,200 of them passed it with a mean of 3.5 points.",
    );
    assert!(
        !text.holds("5% of the students failed the exam"),
        "5% is not 1.5%"
    );
    assert!(
        !text.holds("200 of them passed it with a mean"),
        "200 is not 1,200"
    );
    assert!(!text.holds("passed it with a mean of 3"), "3 is not 3.5");
    assert!(text.holds("1.5% of the students failed the exam"));
}

const TWO: &str = r#"{"results": [
  {"display_name": "Tutors and exams", "doi": "https://doi.org/10.1/preprint", "authorships": [{"author": {"display_name": "Ada Rao"}}],
   "primary_location": {"landing_page_url": "https://example.org/pre"}},
  {"display_name": "Tutors and exams", "doi": "https://doi.org/10.1/journal", "authorships": [{"author": {"display_name": "Ada Rao"}}],
   "primary_location": {"landing_page_url": "https://example.org/jour"}}
]}"#;

// The journal version was retracted. Its DOI must not vanish in the merge.
#[tokio::test(start_paused = true)]
async fn a_retracted_version_is_not_hidden_by_its_preprint() {
    let http = Fake::default()
        .on("arxiv.org/api", 500, "", "")
        .on("openalex", 200, "", TWO);
    let found = Discovery::default().find(&http, "tutors", 5).await.unwrap();
    let dois: Vec<_> = found.iter().filter_map(|p| p.doi.clone()).collect();
    assert!(
        dois.contains(&"10.1/journal".to_string()),
        "only {dois:?} is left to check"
    );
}

// "A paper it can't open is reported as couldn't check" (#12).
#[tokio::test(start_paused = true)]
async fn a_paper_that_cannot_be_opened_is_reported() {
    let http = Fake::default().on("arxiv.org/api", 500, "", "").on("openalex", 200, "", r#"{"results": [
        {"display_name": "Behind a paywall", "doi": "https://doi.org/10.1/wall", "primary_location": {"landing_page_url": "https://example.org/w"}}]}"#)
        .on("works/10.1%2Fwall", 200, "", r#"{"message":{}}"#).on("doi.org/10.1/wall", 403, "text/html", "no");
    let models = Models::new(
        NoModel,
        Keys {
            gemini: Some("k".into()),
            groq: None,
        },
    );
    let r = Researcher::new(http, Arc::new(models), Discovery::default());
    let (sources, _) = r.find(&["tutors".into()]).await.unwrap();
    assert!(
        sources.iter().any(|s| s.id == "10.1/wall"),
        "nothing says that this paper was found and not read"
    );
}
