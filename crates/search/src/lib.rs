//! Finds papers, checks them for retractions and pulls claims out of them.

mod arxiv;
mod discovery;
mod extract;
mod http;
mod openalex;
mod paper;
mod quote;
mod researcher;
mod retraction;
mod text;

pub use discovery::Discovery;
pub use extract::extract;
pub use http::{Fetch, Page, Web};
pub use paper::{Kind, Paper};
pub use quote::Text;
pub use researcher::Researcher;
pub use retraction::{Crossref, Status, Why};
pub use text::read;
