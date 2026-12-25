//! Finds papers and checks them for retractions.

mod http;
mod retraction;

pub use http::{Fetch, Page, Web};
pub use retraction::{Crossref, Status, Why};
