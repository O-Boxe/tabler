//! Provider-independent email indexing and local search.
pub mod normalizer;
pub mod search;
pub mod service;
pub mod sync;

pub use search::MailSearchService;
pub use service::{MailIndexResult, MailIndexService};
pub use sync::{MailSyncReport, MailSyncService};
