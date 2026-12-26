mod common;

use std::time::Duration;

use common::Fake;
use search::{Discovery, Kind};

const FEED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:arxiv="http://arxiv.org/schemas/atom">
  <title>query</title>
  <entry>
    <id>http://arxiv.org/abs/2101.00001v2</id>
    <published>2021-01-01T00:00:00Z</published>
    <title>Tutoring with
      language models</title>
    <author><name>Ada Rao</name></author>
    <author><name>Bo Lin</name></author>
    <arxiv:doi>10.1000/TUTOR</arxiv:doi>
  </entry>
</feed>"#;

const WORKS: &str = r#"{"results": [
  {"id": "https://openalex.org/W1", "display_name": "A blog about tutoring",
   "publication_year": 2024, "doi": null, "authorships": [],
   "primary_location": {"landing_page_url": "https://example.org/post", "pdf_url": null}},
  {"id": "https://openalex.org/W2", "display_name": "Tutoring with language models",
   "publication_year": 2022, "doi": "https://doi.org/10.1000/tutor",
   "authorships": [{"author": {"display_name": "Ada Rao"}}],
   "primary_location": {"landing_page_url": "https://doi.org/10.1000/tutor", "pdf_url": null}}
]}"#;

fn both() -> Fake {
    Fake::default()
        .on("arxiv.org/api", 200, "application/atom+xml", FEED)
        .on("openalex", 200, "application/json", WORKS)
}

#[tokio::test(start_paused = true)]
async fn merges_copies_and_puts_web_pages_last() {
    let found = Discovery::default()
        .find(&both(), "Does tutoring help?", 5)
        .await
        .unwrap();
    assert_eq!(found.len(), 2);
    let paper = &found[0];
    assert_eq!(paper.title, "Tutoring with language models");
    assert_eq!(paper.authors, ["Ada Rao", "Bo Lin"]);
    assert_eq!(paper.year, Some(2021));
    assert_eq!(paper.doi.as_deref(), Some("10.1000/tutor"));
    assert_eq!(paper.arxiv_id.as_deref(), Some("2101.00001"));
    assert_eq!(paper.link, "https://doi.org/10.1000/tutor");
    assert_eq!(
        paper.pdf.as_deref(),
        Some("https://arxiv.org/pdf/2101.00001")
    );
    assert_eq!(found[1].kind, Kind::Web);
}

#[tokio::test(start_paused = true)]
async fn web_pages_are_dropped_first() {
    let found = Discovery::default()
        .find(&both(), "tutoring", 1)
        .await
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, Kind::Paper);
}

#[tokio::test(start_paused = true)]
async fn one_service_down_is_not_a_failure() {
    let http = Fake::default()
        .down("arxiv.org/api")
        .on("openalex", 200, "", WORKS);
    let found = Discovery::default().find(&http, "tutoring", 5).await;
    assert_eq!(found.unwrap().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn both_down_is_a_failure() {
    let http = Fake::default()
        .down("arxiv.org/api")
        .on("openalex", 500, "", "");
    assert!(
        Discovery::default()
            .find(&http, "tutoring", 5)
            .await
            .is_err()
    );
}

#[tokio::test(start_paused = true)]
async fn waits_between_arxiv_calls_and_sends_the_key() {
    let http = both();
    let discovery = Discovery::new(Some("k y".into()));
    discovery.find(&http, "the tutoring", 5).await.unwrap();
    discovery.find(&http, "tutoring", 5).await.unwrap();
    let asked = http.asked.lock().unwrap();
    let arxiv: Vec<_> = asked
        .iter()
        .filter(|a| a.0.contains("arxiv.org/api"))
        .collect();
    assert!(arxiv[1].1 - arxiv[0].1 >= Duration::from_secs(3));
    assert!(arxiv[0].0.contains("search_query=all%3Atutoring&"));
    assert!(asked.iter().any(|a| a.0.ends_with("&api_key=k%20y")));
}
