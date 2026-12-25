//! Checks that a quote really appears in a paper.

/// Shorter quotes match by chance.
const MIN_WORDS: usize = 5;

/// Evens out what PDFs change: line breaks, split words, ligatures and curly marks.
/// Letters, case and punctuation stay as they are.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{ad}' => {}
            '-' if matches!(chars.peek(), Some('\n' | '\r')) => {
                // A word split over two lines.
                while chars.next_if(|c| c.is_whitespace()).is_some() {}
            }
            '‘' | '’' => out.push('\''),
            '“' | '”' => out.push('"'),
            'ﬀ' => out.push_str("ff"),
            'ﬁ' => out.push_str("fi"),
            'ﬂ' => out.push_str("fl"),
            'ﬃ' => out.push_str("ffi"),
            'ﬄ' => out.push_str("ffl"),
            c => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A paper's text, ready to look quotes up in.
pub struct Text(String);

impl Text {
    pub fn new(text: &str) -> Self {
        Self(plain(text))
    }

    pub fn holds(&self, quote: &str) -> bool {
        let quote = plain(quote);
        if quote.split(' ').count() < MIN_WORDS {
            return false;
        }
        // Whole words only, so "10%" is not found inside "110%".
        let edge = |c: Option<char>| !c.is_some_and(char::is_alphanumeric);
        self.0.match_indices(&quote).any(|(at, found)| {
            edge(self.0[..at].chars().next_back())
                && edge(self.0[at + found.len()..].chars().next())
        })
    }
}
