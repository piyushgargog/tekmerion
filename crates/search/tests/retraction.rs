mod common;

use std::time::Duration;

use common::Fake;
use search::{Crossref, Status, Why};

/// Titles and notice types as Crossref listed them. Long titles are cut short.
const PAPERS: [(&str, &str, &[&str], Status); 9] = [
    (
        "10.1057/s41599-025-04787-y",
        "RETRACTED ARTICLE: The effect of ChatGPT on students' learning performance",
        &["retraction", "retraction"],
        Status::Retracted,
    ),
    (
        "10.1016/S0140-6736(97)11096-0",
        "RETRACTED: Ileal-lymphoid-nodular hyperplasia",
        &["correction", "retraction"],
        Status::Retracted,
    ),
    (
        "10.1056/NEJMoa2007621",
        "RETRACTED: Cardiovascular Disease, Drug Therapy, and Mortality in Covid-19",
        &["expression_of_concern", "retraction"],
        Status::Retracted,
    ),
    (
        "10.1016/S0140-6736(20)31180-6",
        "RETRACTED: Hydroxychloroquine or chloroquine",
        &[
            "expression_of_concern",
            "correction",
            "retraction",
            "erratum",
        ],
        Status::Retracted,
    ),
    (
        "10.1073/pnas.2422633122",
        "Generative AI without guardrails can harm learning",
        &["correction"],
        Status::Corrected,
    ),
    (
        "10.1038/s41467-022-28865-w",
        "Improved prediction of protein-protein interactions using AlphaFold2",
        &["correction"],
        Status::Corrected,
    ),
    (
        "10.1038/s41586-020-2649-2",
        "Array programming with NumPy",
        &[],
        Status::Clear,
    ),
    (
        "10.1038/171737a0",
        "Molecular Structure of Nucleic Acids",
        &[],
        Status::Clear,
    ),
    (
        "10.1038/s41586-021-03819-2",
        "Highly accurate protein structure prediction with AlphaFold",
        &[],
        Status::Clear,
    ),
];

fn record(title: &str, types: &[&str]) -> String {
    let updates: Vec<_> = types
        .iter()
        .map(|t| serde_json::json!({ "type": t }))
        .collect();
    serde_json::json!({ "message": { "title": [title], "updated-by": updates } }).to_string()
}

async fn one(http: Fake) -> Status {
    Crossref::default().check(&http, Some("10.1/x")).await
}

#[tokio::test(start_paused = true)]
async fn the_test_papers() {
    let crossref = Crossref::default();
    for (doi, title, types, expected) in PAPERS {
        let http = Fake::default().on("crossref", 200, "application/json", &record(title, types));
        assert_eq!(crossref.check(&http, Some(doi)).await, expected, "{doi}");
    }
}

#[tokio::test(start_paused = true)]
async fn no_doi_is_not_checked_and_sends_nothing() {
    let http = Fake::default();
    let crossref = Crossref::default();
    for doi in [None, Some("  ")] {
        assert_eq!(
            crossref.check(&http, doi).await,
            Status::NotChecked(Why::NoDoi)
        );
    }
    assert!(http.asked.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn titles_concerns_and_notices() {
    for (title, types, expected) in [
        ("[Retracted] A study", &[][..], Status::Retracted),
        ("Retraction: A study", &[], Status::Notice),
        ("Retraction of memory in mice", &[], Status::Notice),
        ("Retractions in science", &[], Status::Clear),
        ("A study", &["partial_retraction"], Status::Concern),
        ("A study", &["retration"], Status::Retracted),
    ] {
        let http = Fake::default().on("crossref", 200, "", &record(title, types));
        assert_eq!(one(http).await, expected, "{title} {types:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_failed_lookup_is_never_clear() {
    let not_listed = Fake::default().on("crossref", 404, "", "");
    assert_eq!(
        one(not_listed).await,
        Status::NotChecked(Why::NotInCrossref)
    );
    let junk = Fake::default().on("crossref", 200, "", "<html>");
    assert_eq!(one(junk).await, Status::NotChecked(Why::BadReply));
    let down = Fake::default().down("crossref");
    assert_eq!(one(down).await, Status::NotChecked(Why::Unreachable));
}

#[tokio::test(start_paused = true)]
async fn a_busy_server_is_asked_again() {
    let http = Fake::default().on("crossref", 429, "", "").on(
        "crossref",
        200,
        "",
        &record("A study", &[]),
    );
    assert_eq!(one(http).await, Status::Clear);
}

#[tokio::test(start_paused = true)]
async fn requests_go_one_at_a_time_at_most_five_a_second() {
    let http = Fake::default().on("crossref", 200, "", &record("A study", &[]));
    let crossref = Crossref::default();
    tokio::join!(
        crossref.check(&http, Some("10.1/a")),
        crossref.check(&http, Some("10.1/b")),
        crossref.check(&http, Some("10.1/c")),
    );
    let asked = http.asked.lock().unwrap();
    for pair in asked.windows(2) {
        assert!(pair[1].1 - pair[0].1 >= Duration::from_millis(200));
    }
}
