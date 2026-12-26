//! One found paper.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    #[default]
    Paper,
    /// Only a landing page: no DOI, arXiv id or PDF.
    Web,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paper {
    pub title: String,
    pub authors: Vec<String>,
    pub year: Option<u16>,
    /// Lower case, without the `https://doi.org/` part.
    pub doi: Option<String>,
    /// Without the version, such as `1706.03762`.
    pub arxiv_id: Option<String>,
    pub link: String,
    pub pdf: Option<String>,
    pub kind: Kind,
}

/// Lower case and bare. arXiv's own DOIs return `None`: the arXiv id covers them,
/// and Crossref does not list them.
pub(crate) fn clean_doi(doi: &str) -> Option<String> {
    let doi = doi.trim().to_lowercase();
    let doi = doi
        .trim_start_matches("https://doi.org/")
        .trim_start_matches("http://doi.org/")
        .trim_start_matches("doi:");
    (doi.starts_with("10.") && !doi.starts_with("10.48550/")).then(|| doi.to_string())
}

/// Takes `2101.00001` out of an address or a DOI that holds it.
pub(crate) fn arxiv_id(text: &str) -> Option<String> {
    let text = text.to_lowercase();
    let rest = ["arxiv.org/abs/", "arxiv.org/pdf/", "10.48550/arxiv."]
        .iter()
        .find_map(|mark| text.split_once(mark).map(|(_, rest)| rest))?;
    let rest = rest.trim_end_matches(".pdf");
    let id = match rest.rsplit_once('v') {
        Some((id, version))
            if !version.is_empty() && version.bytes().all(|b| b.is_ascii_digit()) =>
        {
            id
        }
        _ => rest,
    };
    (!id.is_empty()).then(|| id.to_string())
}

/// One line of single spaces.
pub(crate) fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
