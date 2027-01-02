//! Provider-neutral application service. Business code should depend on this facade,
 //! never directly on Gmail, Graph or IMAP/SMTP implementations.
use crate::{context::RequestContext, error::AppError};

use super::{registry::MailProviderRegistry, types::*};

#[derive(Clone, Default)]
pub struct MailService {
    providers: MailProviderRegistry,
}

impl MailService {
    pub fn new(providers: MailProviderRegistry) -> Self {
        Self { providers }
    }

    pub fn providers(&self) -> Vec<MailProviderInfo> {
        self.providers.list()
    }

    fn provider(&self, account: &MailAccountRef) -> Result<std::sync::Arc<dyn super::provider::MailProvider>, AppError> {
        let provider = self.providers.get(&account.provider_id)
            .ok_or_else(|| AppError::Integration(format!("Mail provider unavailable: {}", account.provider_id)))?;
        if !provider.supports_account(account) {
            return Err(AppError::Validation("Mail account does not belong to this provider.".into()));
        }
        Ok(provider)
    }

    pub fn index_strategy(&self, account: &MailAccountRef) -> Result<super::provider::MailIndexStrategy, AppError> {
        Ok(self.provider(account)?.index_strategy())
    }

    pub fn capabilities(&self, account: &MailAccountRef) -> Result<MailCapabilities, AppError> {
        let mut capabilities = self.provider(account)?.capabilities();
        // Drafts are managed by Tabler and therefore available independently
        // of the remote provider's own draft implementation.
        capabilities.drafts = true;
        Ok(capabilities)
    }

    pub async fn test_connection(&self, account: &MailAccountRef, context: &RequestContext) -> Result<MailConnectionTest, AppError> {
        self.provider(account)?.test_connection(account, context).await
    }

    pub async fn folders(&self, account: &MailAccountRef, context: &RequestContext) -> Result<Vec<MailFolder>, AppError> {
        self.provider(account)?.list_folders(account, context).await
    }

    pub async fn messages(&self, account: &MailAccountRef, query: MailMessageQuery, context: &RequestContext) -> Result<MailMessagePage, AppError> {
        self.provider(account)?.list_messages(account, query, context).await
    }

    pub async fn search_provider(&self, account: &MailAccountRef, query: MailMessageQuery, context: &RequestContext) -> Result<Option<MailMessagePage>, AppError> {
        self.provider(account)?.search_messages(account, query, context).await
    }

    pub async fn message(&self, account: &MailAccountRef, message_id: &str, context: &RequestContext) -> Result<MailMessage, AppError> {
        self.provider(account)?.get_message(account, message_id, context).await
    }

    pub async fn thread(&self, account: &MailAccountRef, thread_id: &str, context: &RequestContext) -> Result<Vec<MailMessage>, AppError> {
        self.provider(account)?.get_thread(account, thread_id, context).await
    }

    pub async fn download_attachment(&self, account: &MailAccountRef, message_id: &str, attachment_id: &str, context: &RequestContext) -> Result<Vec<u8>, AppError> {
        self.provider(account)?.download_attachment(account, message_id, attachment_id, context).await
    }

    pub async fn send(&self, account: &MailAccountRef, request: MailSendRequest, context: &RequestContext) -> Result<MailSendResult, AppError> {
        self.provider(account)?.send_message(account, request, context).await
    }

    pub async fn set_read(&self, account: &MailAccountRef, message_id: &str, is_read: bool, context: &RequestContext) -> Result<(), AppError> {
        self.provider(account)?.set_read(account, message_id, is_read, context).await
    }

    pub async fn set_starred(&self, account: &MailAccountRef, message_id: &str, is_starred: bool, context: &RequestContext) -> Result<(), AppError> {
        self.provider(account)?.set_starred(account, message_id, is_starred, context).await
    }

    pub async fn move_message(&self, account: &MailAccountRef, message_id: &str, destination_folder_id: &str, context: &RequestContext) -> Result<(), AppError> {
        self.provider(account)?.move_message(account, message_id, destination_folder_id, context).await
    }

    pub async fn delete_message(&self, account: &MailAccountRef, message_id: &str, context: &RequestContext) -> Result<(), AppError> {
        self.provider(account)?.delete_message(account, message_id, context).await
    }
}
