//! Finds papers and checks them for retractions.

mod arxiv;
mod discovery;
mod http;
mod openalex;
mod paper;
mod retraction;

pub use discovery::Discovery;
pub use http::{Fetch, Page, Web};
pub use paper::{Kind, Paper};
pub use retraction::{Crossref, Status, Why};
