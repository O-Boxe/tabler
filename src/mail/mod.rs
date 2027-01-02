//! Provider-independent email capabilities for Tabler.
pub mod accounts;
pub mod accounts_handler;
pub mod oauth;
pub mod oauth_handler;
pub mod gmail;\npub mod outlook;\npub mod outlook_oauth;\npub mod outlook_oauth_handler;
pub mod provider;
pub mod registry;
pub mod service;
pub mod types;

pub use accounts::MailAccountService;
pub use gmail::GmailProvider;\npub use outlook::OutlookProvider;
pub use provider::MailProvider;
pub use registry::MailProviderRegistry;
pub use service::MailService;
pub use types::*;

pub mod indexing;
