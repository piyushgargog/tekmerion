use tekmerion_core::{Kind, NewSource, Problem, Report};

#[test]
fn the_example_matches_the_types() {
    let text = include_str!("../example-report.json");
    let report: Report = serde_json::from_str(text).unwrap();
    // Reading drops fields it doesn't know, so compare what comes back out.
    let again: serde_json::Value = serde_json::to_value(&report).unwrap();
    assert_eq!(
        again,
        serde_json::from_str::<serde_json::Value>(text).unwrap()
    );
}

#[test]
fn one_paper_is_saved_once_however_its_doi_is_written() {
    let mut report = Report::new("r".into(), Kind::Draft, "t", "now").unwrap();
    let paper = |doi: &str| NewSource {
        title: "Paper".into(),
        doi: Some(doi.into()),
        ..NewSource::default()
    };
    let saved = report.add_source(paper("https://doi.org/10.1057/S41599-025-04787-Y"));
    assert_eq!(saved.unwrap().doi.unwrap(), "10.1057/s41599-025-04787-y");
    let again = report.add_source(paper("doi: 10.1057/s41599-025-04787-y"));
    assert_eq!(
        again,
        Err(Problem::Invalid("s1 already has this DOI".into()))
    );
    assert_eq!(report.sources.len(), 1);
}
