//! Contract implemented by Gmail, Microsoft Graph, IMAP/SMTP and other adapters.
use async_trait::async_trait;
use uuid::Uuid;

use crate::{context::RequestContext, error::AppError};

use super::types::{
    MailAccountRef, MailCapabilities, MailConnectionTest, MailFolder, MailMessage,
    MailMessagePage, MailMessageQuery, MailProviderInfo, MailSendRequest, MailSendResult,
};

#[async_trait]
pub trait MailProvider: Send + Sync {
    fn info(&self) -> MailProviderInfo;

    /// Reports the operations actually supported by this account/provider combination.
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

    async fn get_message(
        &self,
        account: &MailAccountRef,
        message_id: &str,
        context: &RequestContext,
    ) -> Result<MailMessage, AppError>;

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
