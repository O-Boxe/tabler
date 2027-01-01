//! Provider-independent email indexing and local search.
pub mod normalizer;
pub mod search;
pub mod service;

pub use search::MailSearchService;
pub use service::{MailIndexResult, MailIndexService};
