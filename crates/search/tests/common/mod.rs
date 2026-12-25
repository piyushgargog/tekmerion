//! A fake network. Each address part has a queue of replies.

use std::collections::VecDeque;
use std::sync::Mutex;

use search::{Fetch, Page};
use tokio::time::Instant;

type Reply = Result<(u16, &'static str, Vec<u8>), String>;

#[derive(Default)]
pub struct Fake {
    routes: Mutex<Vec<(String, VecDeque<Reply>)>>,
    pub asked: Mutex<Vec<(String, Instant)>>,
}

impl Fake {
    pub fn on(self, part: &str, status: u16, kind: &'static str, body: &str) -> Self {
        self.push(part, Ok((status, kind, body.as_bytes().to_vec())))
    }

    pub fn down(self, part: &str) -> Self {
        self.push(part, Err("no network".into()))
    }

    fn push(self, part: &str, reply: Reply) -> Self {
        {
            let mut routes = self.routes.lock().unwrap();
            match routes.iter_mut().find(|(p, _)| p == part) {
                Some((_, queue)) => queue.push_back(reply),
                None => routes.push((part.into(), VecDeque::from([reply]))),
            }
        }
        self
    }
}

impl Fetch for Fake {
    async fn get(&self, url: &str) -> Result<Page, String> {
        self.asked
            .lock()
            .unwrap()
            .push((url.into(), Instant::now()));
        let mut routes = self.routes.lock().unwrap();
        let (_, queue) = routes
            .iter_mut()
            .find(|(part, _)| url.contains(part.as_str()))
            .unwrap_or_else(|| panic!("unexpected request: {url}"));
        // The last reply repeats.
        let reply = if queue.len() > 1 {
            queue.pop_front().unwrap()
        } else {
            queue[0].clone()
        };
        reply.map(|(status, kind, body)| Page {
            status,
            content_type: kind.into(),
            retry_after: None,
            body,
        })
    }
}
