//! Finds papers and checks them for retractions.

mod arxiv;
mod http;
mod openalex;
mod paper;
mod retraction;

pub use http::{Fetch, Page, Web};
pub use paper::{Kind, Paper};
pub use retraction::{Crossref, Status, Why};
