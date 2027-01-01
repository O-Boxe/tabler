//! Provider-independent email capabilities for Tabler.
pub mod provider;
pub mod registry;
pub mod service;
pub mod types;

pub use provider::MailProvider;
pub use registry::MailProviderRegistry;
pub use service::MailService;
pub use types::*;

pub mod indexing;
