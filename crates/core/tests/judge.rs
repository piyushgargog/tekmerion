use tekmerion_core::{
    Kind, LinkedBy, Links, NewClaim, NewLine, NewSource, Notice, Reason, Report, Review, State,
    Suggestion, Verdict,
};

fn example() -> Report {
    serde_json::from_str(include_str!("../example-report.json")).unwrap()
}

/// A report with these sources, and one checked claim from each: c1 from s1,
/// and so on.
fn report(kind: Kind, sources: usize) -> Report {
    let mut r = Report::new("r".into(), kind, "t", "now").unwrap();
    for n in 1..=sources {
        let title = format!("Paper {n}");
        r.add_source(NewSource {
            title,
            ..NewSource::default()
        })
        .unwrap();
        let source_id = format!("s{n}");
        let claim = NewClaim {
            source_id,
            text: "t".into(),
            quote: "q".into(),
        };
        let id = r.add_claim(claim, "now").unwrap().id;
        review(&mut r, &id, Verdict::Supported, None);
    }
    r
}

fn review(r: &mut Report, claim: &str, verdict: Verdict, origin: Option<&str>) {
    let origin = origin.map(String::from);
    let disputed_by = vec![];
    r.set_review(
        claim,
        Review {
            verdict,
            origin,
            disputed_by,
        },
    )
    .unwrap();
}

fn line(r: &mut Report, claims: &[&str], rests_on: &[&str]) {
    let own = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
    let new = NewLine {
        text: "A line.".into(),
        claims: own(claims),
        rests_on: own(rests_on),
    };
    r.add_line(new, LinkedBy::Agent).unwrap();
}

fn cross(r: &mut Report, ids: &[&str]) {
    for id in ids {
        r.cross_out(id, true).unwrap();
    }
}

fn states(r: &Report) -> Vec<State> {
    r.judge().into_iter().map(|s| s.state).collect()
}

/// Every way to cross out the four papers in the example. S stands, F falls,
/// C check again. The letters come from `prototype/report.js`, except where a
/// retracted paper is all that is left but nothing was crossed out: there the
/// prototype says the line stands, and we say check again.
#[test]
fn every_way_to_cross_out_the_example() {
    let table = [
        ("", "SCCSS"),
        ("1", "SFCSS"),
        ("2", "CCCSS"),
        ("12", "FFCSS"),
        ("3", "SCCCF"),
        ("13", "SFCCF"),
        ("23", "CCCCF"),
        ("123", "FFCCF"),
        ("4", "SCCSS"),
        ("14", "SFCSS"),
        ("24", "CCCSS"),
        ("124", "FFCSS"),
        ("34", "SCCFF"),
        ("134", "SFCFF"),
        ("234", "CCCFF"),
        ("1234", "FFCFF"),
    ];
    for (crossed, expected) in table {
        let mut r = example();
        for n in crossed.chars() {
            cross(&mut r, &[&format!("s{n}")]);
        }
        let got: String = states(&r)
            .into_iter()
            .map(|s| match s {
                State::Stands => 'S',
                State::Falls => 'F',
                State::CheckAgain => 'C',
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(got, expected, "crossed out: {crossed:?}");
    }
}

#[test]
fn it_says_why_and_offers_the_suggestion_only_while_that_holds() {
    let mut r = example();
    cross(&mut r, &["s1"]);
    let now = r.judge();
    assert_eq!(
        (now[0].left.as_slice(), now[0].gone.as_slice()),
        (&["s2".to_string()][..], &["s1".to_string()][..])
    );
    assert_eq!(now[1].reason, Some(Reason::SourcesGone));
    assert!(now[1].offer_suggestion);
    assert_eq!(now[2].reason, Some(Reason::LineChanged));
    assert_eq!(now[2].because, ["l2"]);

    // The suggested line needs papers 2 and 3.
    r.set_notice("s3", Notice::Retracted, None).unwrap();
    assert!(!r.judge()[1].offer_suggestion);
}

#[test]
fn drafts_and_questions_get_the_same_answer() {
    let run = |kind| {
        let mut r = report(kind, 2);
        line(&mut r, &["c1", "c2"], &[]);
        line(&mut r, &["c1"], &[]);
        line(&mut r, &[], &["l2"]);
        cross(&mut r, &["s1"]);
        r.judge()
    };
    assert_eq!(run(Kind::Draft), run(Kind::Question));
}

#[test]
fn a_source_that_only_repeats_another_is_not_independent() {
    let mut r = report(Kind::Draft, 2);
    line(&mut r, &["c1", "c2"], &[]);
    review(&mut r, "c2", Verdict::Supported, Some("s1"));
    assert_eq!(states(&r), [State::Stands]);
    cross(&mut r, &["s1"]);
    assert_eq!(r.judge()[0].reason, Some(Reason::LeftNotIndependent));
}

#[test]
fn counting_through_a_third_source_is_found_even_in_a_circle() {
    let mut r = report(Kind::Draft, 3);
    line(&mut r, &["c1", "c3"], &[]);
    r.set_includes("s3", vec!["s2".into()]).unwrap();
    r.set_includes("s2", vec!["s3".into(), "s1".into()])
        .unwrap();
    assert_eq!(states(&r), [State::Stands]);
    cross(&mut r, &["s1"]);
    assert_eq!(states(&r), [State::CheckAgain]);
}

#[test]
fn two_weak_sources_do_not_make_a_strong_one() {
    let mut r = report(Kind::Draft, 3);
    line(&mut r, &["c1", "c2", "c3"], &[]);
    r.set_notice("s2", Notice::Retracted, None).unwrap();
    r.set_includes("s3", vec!["s1".into()]).unwrap();
    cross(&mut r, &["s1"]);
    assert_eq!(states(&r), [State::CheckAgain]);
}

#[test]
fn a_quote_that_does_not_support_the_line_does_not_hold_it_up() {
    let mut r = report(Kind::Draft, 2);
    line(&mut r, &["c1"], &[]);
    line(&mut r, &["c1", "c2"], &[]);
    review(&mut r, "c1", Verdict::NotSupported, None);
    assert_eq!(states(&r), [State::Falls, State::Stands]);
    assert_eq!(r.judge()[0].reason, Some(Reason::NotSupported));
}

#[test]
fn a_dropped_line_marks_what_rested_on_it_and_can_be_put_back() {
    let mut r = report(Kind::Draft, 2);
    line(&mut r, &["c1"], &[]);
    line(&mut r, &["c2"], &["l1"]);
    line(&mut r, &[], &["l2"]);
    r.drop_line("l1", true).unwrap();
    assert_eq!(
        states(&r),
        [State::Dropped, State::CheckAgain, State::CheckAgain]
    );
    r.drop_line("l1", false).unwrap();
    assert_eq!(states(&r), [State::Stands; 3]);
}

#[test]
fn a_line_that_cites_nothing_never_stands() {
    let mut r = report(Kind::Draft, 1);
    line(&mut r, &[], &[]);
    line(&mut r, &[], &["l1"]);
    assert_eq!(states(&r), [State::NoSource, State::CheckAgain]);
    let links = Links {
        claims: vec!["c1".into()],
        rests_on: vec![],
    };
    r.set_links("l1", links, LinkedBy::User).unwrap();
    assert_eq!(states(&r), [State::Stands, State::Stands]);
}

#[test]
fn a_line_that_stands_is_not_offered_a_new_wording() {
    let mut r = report(Kind::Draft, 2);
    line(&mut r, &["c1"], &[]);
    let new = Suggestion {
        text: "New.".into(),
        claims: vec!["c2".into()],
    };
    r.suggest("l1", Some(new)).unwrap();
    assert!(!r.judge()[0].offer_suggestion);
    cross(&mut r, &["s1"]);
    assert!(r.judge()[0].offer_suggestion);
}

#[test]
fn a_source_that_counted_a_retracted_one_is_not_independent() {
    let mut r = report(Kind::Draft, 3);
    line(&mut r, &["c2"], &[]);
    line(&mut r, &["c3"], &[]);
    r.set_includes("s2", vec!["s1".into()]).unwrap();
    r.set_includes("s3", vec!["s2".into()]).unwrap();
    assert_eq!(states(&r), [State::Stands, State::Stands]);
    // Nobody crossed it out, but the publisher took it back.
    r.set_notice("s1", Notice::Retracted, None).unwrap();
    assert_eq!(states(&r), [State::CheckAgain, State::CheckAgain]);
    assert_eq!(r.judge()[0].reason, Some(Reason::LeftNotIndependent));
}

#[test]
fn repeating_a_source_that_counted_a_bad_one_is_not_independent() {
    let mut r = report(Kind::Draft, 3);
    line(&mut r, &["c3"], &[]);
    review(&mut r, "c3", Verdict::Supported, Some("s2"));
    r.set_includes("s2", vec!["s1".into()]).unwrap();
    assert_eq!(states(&r), [State::Stands]);
    cross(&mut r, &["s1"]);
    assert_eq!(states(&r), [State::CheckAgain]);
}

#[test]
fn a_line_nobody_checked_never_stands() {
    let mut r = report(Kind::Draft, 2);
    let claim = NewClaim {
        source_id: "s1".into(),
        text: "t".into(),
        quote: "q".into(),
    };
    r.add_claim(claim, "now").unwrap(); // c3, not reviewed
    line(&mut r, &["c3"], &[]);
    line(&mut r, &["c1"], &["l1"]);
    line(&mut r, &["c1", "c3"], &[]);
    let not_checked = [State::NotChecked, State::NotChecked, State::Stands];
    assert_eq!(states(&r), not_checked);
    assert_eq!(r.judge()[0].reason, Some(Reason::LeftNotChecked));
    assert_eq!(r.judge()[1].reason, Some(Reason::LineNotChecked));
    for verdict in [Verdict::Unclear, Verdict::CouldNotOpen] {
        review(&mut r, "c3", verdict, None);
        assert_eq!(states(&r), not_checked);
    }
    review(&mut r, "c3", Verdict::Supported, None);
    assert_eq!(states(&r), [State::Stands; 3]);
}
