//! Provider-independent email indexing pipeline.
pub mod normalizer;
pub mod service;

pub use service::{MailIndexResult, MailIndexService};
