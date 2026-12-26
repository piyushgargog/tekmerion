//! Reads OpenAlex's JSON answers.

use serde_json::Value;

use crate::http::encode;
use crate::paper::{Kind, Paper, arxiv_id, clean_doi, squash};

/// The key is optional. It raises the daily budget.
pub(crate) fn url(words: &[&str], limit: usize, key: Option<&str>) -> String {
    let mut url = format!(
        "https://api.openalex.org/works?search={}&per_page={limit}",
        encode(&words.join(" "))
    );
    if let Some(key) = key {
        url.push_str("&api_key=");
        url.push_str(&encode(key));
    }
    url
}

pub(crate) fn read(body: &[u8]) -> Result<Vec<Paper>, String> {
    let reply: Value = serde_json::from_slice(body).map_err(|_| "OpenAlex sent bad JSON")?;
    let results = reply["results"]
        .as_array()
        .ok_or("OpenAlex sent no results list")?;
    Ok(results.iter().filter_map(work).collect())
}

fn work(work: &Value) -> Option<Paper> {
    let title = squash(work["display_name"].as_str()?);
    let places = [&work["best_oa_location"], &work["primary_location"]];
    let first = |field: &str| {
        places
            .iter()
            .find_map(|p| p[field].as_str())
            .map(str::to_string)
    };
    let raw_doi = work["doi"].as_str().unwrap_or("");
    let landing = first("landing_page_url");
    let pdf = first("pdf_url");
    let arxiv_id = [Some(raw_doi), landing.as_deref(), pdf.as_deref()]
        .into_iter()
        .flatten()
        .find_map(arxiv_id);
    let doi = clean_doi(raw_doi);
    let kind = if doi.is_none() && arxiv_id.is_none() && pdf.is_none() {
        Kind::Web
    } else {
        Kind::Paper
    };
    let link = match &doi {
        Some(doi) => format!("https://doi.org/{doi}"),
        None => landing.or_else(|| work["id"].as_str().map(str::to_string))?,
    };
    let authors = work["authorships"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["author"]["display_name"].as_str())
        .map(squash)
        .collect();
    Some(Paper {
        title,
        authors,
        year: work["publication_year"]
            .as_u64()
            .and_then(|y| u16::try_from(y).ok()),
        doi,
        arxiv_id,
        link,
        pdf,
        kind,
    })
}
