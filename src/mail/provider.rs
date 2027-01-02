//! Contract implemented by Gmail, Microsoft Graph, IMAP/SMTP and other adapters.
use async_trait::async_trait;
use uuid::Uuid;

use crate::{context::RequestContext, error::AppError};

use super::indexing::normalizer::NormalizedMailMessage;
use super::types::{
    MailAccountRef, MailCapabilities, MailConnectionTest, MailFolder, MailMessage,
    MailMessagePage, MailMessageQuery, MailProviderInfo, MailSendRequest, MailSendResult,
};

/// One provider-neutral page returned by an adapter during synchronization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailIndexStrategy {
    /// Store message metadata and content locally for provider-independent search.
    Full,
    /// Delegate listing and search to the provider without bulk-copying the mailbox.
    Native,
}

#[derive(Debug, Clone)]
pub struct MailProviderSyncBatch {
    pub messages: Vec<NormalizedMailMessage>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[async_trait]
pub trait MailProvider: Send + Sync {
    fn info(&self) -> MailProviderInfo;

    /// Reports the operations actually supported by this account/provider combination.
    fn index_strategy(&self) -> MailIndexStrategy {
        MailIndexStrategy::Full
    }

    fn capabilities(&self) -> MailCapabilities {
        self.info().capabilities
    }

    async fn test_connection(
        &self,
        account: &MailAccountRef,
        context: &RequestContext,
    ) -> Result<MailConnectionTest, AppError>;

    async fn list_folders(
        &self,
        account: &MailAccountRef,
        context: &RequestContext,
    ) -> Result<Vec<MailFolder>, AppError>;

    async fn list_messages(
        &self,
        account: &MailAccountRef,
        query: MailMessageQuery,
        context: &RequestContext,
    ) -> Result<MailMessagePage, AppError>;

    /// Search the provider directly without downloading message bodies. Returns None
    /// when this provider has no native-search implementation.
    async fn search_messages(
        &self,
        _account: &MailAccountRef,
        _query: MailMessageQuery,
        _context: &RequestContext,
    ) -> Result<Option<MailMessagePage>, AppError> {
        Ok(None)
    }

    async fn get_message(
        &self,
        account: &MailAccountRef,
        message_id: &str,
        context: &RequestContext,
    ) -> Result<MailMessage, AppError>;

    /// Fetches all messages belonging to a provider conversation, including bodies.
    async fn get_thread(
        &self,
        _account: &MailAccountRef,
        _thread_id: &str,
        _context: &RequestContext,
    ) -> Result<Vec<MailMessage>, AppError> {
        Err(AppError::Integration("This mail provider does not support conversation retrieval.".into()))
    }

    async fn download_attachment(
        &self,
        _account: &MailAccountRef,
        _message_id: &str,
        _attachment_id: &str,
        _context: &RequestContext,
    ) -> Result<Vec<u8>, AppError> {
        Err(AppError::Integration("This mail provider does not support attachment downloads.".into()))
    }

    async fn send_message(
        &self,
        account: &MailAccountRef,
        request: MailSendRequest,
        context: &RequestContext,
    ) -> Result<MailSendResult, AppError>;

    async fn set_read(
        &self,
        account: &MailAccountRef,
        message_id: &str,
        is_read: bool,
        context: &RequestContext,
    ) -> Result<(), AppError>;

    async fn set_starred(
        &self,
        _account: &MailAccountRef,
        _message_id: &str,
        _is_starred: bool,
        _context: &RequestContext,
    ) -> Result<(), AppError> {
        Err(AppError::Integration("This mail provider does not support starring messages.".into()))
    }

    async fn move_message(
        &self,
        account: &MailAccountRef,
        message_id: &str,
        destination_folder_id: &str,
        context: &RequestContext,
    ) -> Result<(), AppError>;

    async fn delete_message(
        &self,
        account: &MailAccountRef,
        message_id: &str,
        context: &RequestContext,
    ) -> Result<(), AppError>;

    /// Fetch a page of provider changes using an opaque provider cursor.
    async fn fetch_sync_batch(
        &self,
        _account: &MailAccountRef,
        _cursor: Option<&str>,
        _limit: u16,
        _context: &RequestContext,
    ) -> Result<MailProviderSyncBatch, AppError> {
        Err(AppError::Integration("This mail provider does not implement incremental synchronization.".into()))
    }

    /// Fetch full content for previously discovered message IDs.
    /// Providers whose discovery phase already returns bodies can use the default.
    async fn fetch_message_content(
        &self,
        _account: &MailAccountRef,
        _message_ids: &[String],
        _context: &RequestContext,
    ) -> Result<Vec<NormalizedMailMessage>, AppError> {
        Ok(Vec::new())
    }

    /// Approximate number of messages currently present in the account, when available.
    async fn estimated_message_count(&self, _account: &MailAccountRef, _context: &RequestContext) -> Result<Option<u64>, AppError> {
        Ok(None)
    }

    /// Provider-specific cursor for delta queries / IMAP UID tracking.
    async fn sync_cursor(
        &self,
        _account: &MailAccountRef,
        _context: &RequestContext,
    ) -> Result<Option<String>, AppError> {
        Ok(None)
    }

    /// A stable account identity is useful when OAuth providers return aliases.
    fn supports_account(&self, account: &MailAccountRef) -> bool {
        account.uuid != Uuid::nil() && account.provider_id == self.info().id
    }
}
