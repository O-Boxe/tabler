//! Provider-independent email capabilities for Tabler.
pub mod accounts;
pub mod drafts;
pub mod accounts_handler;
pub mod oauth;
pub mod oauth_handler;
pub mod gmail;
pub mod imap;
pub mod outlook;
pub mod outlook_oauth;
pub mod outlook_oauth_handler;
pub mod provider;
pub mod registry;
pub mod service;
pub mod types;

pub use accounts::MailAccountService;
pub use gmail::GmailProvider;
pub use imap::ImapProvider;
pub use outlook::OutlookProvider;
pub use provider::MailProvider;
pub use registry::MailProviderRegistry;
pub use service::MailService;
pub use types::*;

pub mod indexing;
