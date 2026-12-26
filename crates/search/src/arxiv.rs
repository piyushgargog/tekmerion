//! Reads arXiv's Atom answers.

use std::time::Duration;

use roxmltree::{Document, Node};

use crate::http::encode;
use crate::paper::{Kind, Paper, arxiv_id, clean_doi, squash};

/// arXiv asks for about 3 seconds between calls.
pub(crate) const GAP: Duration = Duration::from_secs(3);

const ATOM: &str = "http://www.w3.org/2005/Atom";
const ARXIV: &str = "http://arxiv.org/schemas/atom";

pub(crate) fn url(words: &[&str], limit: usize) -> String {
    let query = words
        .iter()
        .map(|w| format!("all:{w}"))
        .collect::<Vec<_>>()
        .join(" AND ");
    format!(
        "https://export.arxiv.org/api/query?search_query={}&max_results={limit}",
        encode(&query)
    )
}

pub(crate) fn read(body: &[u8]) -> Result<Vec<Paper>, String> {
    let text = std::str::from_utf8(body).map_err(|_| "arXiv sent unreadable text")?;
    let feed = Document::parse(text).map_err(|e| format!("arXiv sent bad XML: {e}"))?;
    if !feed.root_element().has_tag_name((ATOM, "feed")) {
        return Err("arXiv did not send a feed".into());
    }
    Ok(feed
        .root_element()
        .children()
        .filter(|n| n.has_tag_name((ATOM, "entry")))
        .filter_map(entry)
        .collect())
}

fn entry(node: Node) -> Option<Paper> {
    let child = |space: &str, name: &str| {
        node.children()
            .find(|n| n.has_tag_name((space, name)))
            .and_then(|n| n.text())
            .map(squash)
    };
    let link = child(ATOM, "id")?;
    // An error comes back as an entry that is not a paper.
    let id = arxiv_id(&link)?;
    let authors = node
        .children()
        .filter(|n| n.has_tag_name((ATOM, "author")))
        .flat_map(|a| a.children().filter(|n| n.has_tag_name((ATOM, "name"))))
        .filter_map(|n| n.text().map(squash))
        .collect();
    let doi = child(ARXIV, "doi").and_then(|d| clean_doi(&d));
    Some(Paper {
        title: child(ATOM, "title")?,
        authors,
        year: child(ATOM, "published").and_then(|d| d.get(..4)?.parse().ok()),
        pdf: Some(format!("https://arxiv.org/pdf/{id}")),
        arxiv_id: Some(id),
        link: match &doi {
            Some(doi) => format!("https://doi.org/{doi}"),
            None => link,
        },
        doi,
        kind: Kind::Paper,
    })
}
