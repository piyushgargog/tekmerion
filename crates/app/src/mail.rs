//! Emails about a retraction found after the report was made.

use std::future::Future;

use lettre::message::Mailbox;
use lettre::message::header::{ContentType, Header, HeaderName, HeaderValue};
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use server::Letter;
use tekmerion_core::Kind;

pub const SUBJECT: &str = "A paper in your report was retracted";

pub trait Mail: Send + Sync {
    /// `off` turns the emails off with one POST request.
    fn send(
        &self,
        to: &str,
        text: String,
        off: &str,
    ) -> impl Future<Output = Result<(), String>> + Send;
}

pub struct Smtp {
    from: Mailbox,
    server: AsyncSmtpTransport<Tokio1Executor>,
}

impl Smtp {
    /// `address` is like `smtps://user:password@smtp.example.com`.
    pub fn new(address: &str, from: &str) -> Result<Self, String> {
        // The address holds a password, so no error repeats it.
        if !address.starts_with("smtps://") && !address.contains("tls=required") {
            return Err("TEKMERION_SMTP must start with smtps://, or have ?tls=required".into());
        }
        Ok(Self {
            from: from
                .parse()
                .map_err(|_| "TEKMERION_MAIL_FROM is not an email address")?,
            server: AsyncSmtpTransport::<Tokio1Executor>::from_url(address)
                .map_err(|_| "TEKMERION_SMTP is not a mail server's address")?
                .build(),
        })
    }
}

impl Mail for Smtp {
    async fn send(&self, to: &str, text: String, off: &str) -> Result<(), String> {
        let message = message(self.from.clone(), to, text, off)?;
        let sent = self.server.send(message).await;
        sent.map(|_| ()).map_err(|e| e.to_string())
    }
}

fn message(from: Mailbox, to: &str, text: String, off: &str) -> Result<Message, String> {
    let to = to.parse().map_err(|_| "not an email address")?;
    Message::builder()
        .from(from)
        .to(Mailbox::new(None, to))
        .subject(SUBJECT)
        .header(Unsubscribe(format!("<{off}>")))
        .header(OneClick)
        .header(ContentType::TEXT_PLAIN)
        .body(text)
        .map_err(|e| e.to_string())
}

/// Mail programs show a button for these two, so it takes one click (RFC 8058).
#[derive(Clone)]
struct Unsubscribe(String);

impl Header for Unsubscribe {
    fn name() -> HeaderName {
        HeaderName::new_from_ascii_str("List-Unsubscribe")
    }

    fn parse(s: &str) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        Ok(Self(s.into()))
    }

    fn display(&self) -> HeaderValue {
        HeaderValue::new(Self::name(), self.0.clone())
    }
}

#[derive(Clone)]
struct OneClick;

impl Header for OneClick {
    fn name() -> HeaderName {
        HeaderName::new_from_ascii_str("List-Unsubscribe-Post")
    }

    fn parse(_: &str) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        Ok(Self)
    }

    fn display(&self) -> HeaderValue {
        HeaderValue::new(Self::name(), "List-Unsubscribe=One-Click".into())
    }
}

/// `site` is the website's address, without a slash at the end.
pub fn write(letter: &Letter, site: &str, off: &str) -> String {
    let mut text = String::from("A paper you used was retracted after your report was made.\n");
    for item in &letter.items {
        let news = &item.news;
        text += &format!(
            "\nReport: {}\nPaper: {}\n",
            news.report_title, news.source_title
        );
        if news.lines.is_empty() {
            text += "No line lost its only support, but look at the ones that cite it.\n";
            continue;
        }
        text += "Lines to look at again:\n";
        for (id, words) in news.lines.iter().zip(&item.texts) {
            let number = id.trim_start_matches('l');
            // An email passes through other companies, so a private draft's
            // words stay out of it.
            text += &match item.kind {
                Kind::Draft => format!("- Line {number}\n"),
                Kind::Question => format!("- Line {number}: {words}\n"),
            };
        }
    }
    text += &format!(
        "\nOpen your reports: {site}\n\n\
         We only know about retractions that Crossref lists, so a paper we did not \
         mention can still have a problem.\n\n\
         Stop these emails: {off}\n"
    );
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_email_has_a_one_click_way_out() {
        let from = "Tekmerion <hello@example.com>".parse().unwrap();
        let off = "https://site.example/api/mail/off?key=abc";
        let made = message(from, "me@example.com", "Line 2: “é”".into(), off).unwrap();
        let raw = String::from_utf8(made.formatted()).unwrap();
        assert!(
            raw.contains(&format!("List-Unsubscribe: <{off}>\r\n")),
            "{raw}"
        );
        assert!(raw.contains("List-Unsubscribe-Post: List-Unsubscribe=One-Click\r\n"));
        assert!(raw.contains("charset=utf-8"));
    }

    #[test]
    fn a_password_is_never_sent_in_the_open_or_shown() {
        for bad in ["smtp://me:hunter2@mail.example", "smtps://me:hunter2@"] {
            let error = Smtp::new(bad, "a@example.com").err();
            assert!(!error.unwrap_or_default().contains("hunter2"));
        }
        assert!(Smtp::new("smtp://me:hunter2@mail.example", "a@example.com").is_err());
        assert!(Smtp::new("smtps://me:hunter2@mail.example", "a@example.com").is_ok());
    }
}
