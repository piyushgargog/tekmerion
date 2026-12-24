//! A fake network. No keys, no real calls.

use agents::{Claim, Keys, Models, Reply, Transport, Verdict, review};
use serde_json::{Value, json};

struct Answers(Value);

impl Transport for Answers {
    async fn post(&self, _: &str, _: &[(&str, String)], _: &Value) -> Result<Reply, String> {
        let content = json!({ "answers": self.0 }).to_string();
        Ok(Reply {
            status: 200,
            retry_after: None,
            body: json!({ "choices": [{ "message": { "content": content } }] }),
        })
    }
}

fn claim(id: &str, quote: &str) -> Claim {
    Claim {
        id: id.into(),
        text: format!("claim {id}"),
        quote: quote.into(),
        source_id: format!("s-{id}"),
        review: None,
    }
}

#[tokio::test]
async fn keeps_only_what_points_into_the_record() {
    let keys = Keys {
        groq: Some("test".into()),
        ..Keys::default()
    };
    let models = Models::new(
        Answers(json!([
            { "n": 0, "answer": { "verdict": "supported", "origin": "s-b",
                                  "disputed_by": ["b", "a", "made-up"] } },
            { "n": 1, "answer": { "verdict": "unclear", "origin": "some famous paper" } },
            { "n": 2, "answer": { "verdict": "probably" } },
        ])),
        keys,
    );
    let mut claims = vec![
        claim("a", "q"),
        claim("b", "q"),
        claim("c", "q"),
        claim("d", "  "),
    ];
    review(&models, &mut claims).await.unwrap();

    let a = claims[0].review.as_ref().unwrap();
    assert_eq!(a.origin.as_deref(), Some("s-b"));
    assert_eq!(a.disputed_by, ["b"]);
    assert_eq!(claims[1].review.as_ref().unwrap().origin, None);
    assert!(claims[2].review.is_none());
    let d = claims[3].review.as_ref().unwrap();
    assert_eq!(d.verdict, Verdict::NotSupported);
}
