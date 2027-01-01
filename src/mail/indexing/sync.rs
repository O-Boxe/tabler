//! Provider-independent mail synchronization orchestration.
use chrono::{Duration, Utc};
use sea_orm::{
    sea_query::Expr, ActiveModelTrait, ActiveValue::Set, ColumnTrait,
    DatabaseConnection, EntityTrait, QueryFilter,
};
use uuid::Uuid;

use crate::{
    context::RequestContext,
    entities::{mail_accounts, mail_sync_states},
    error::AppError,
    mail::{indexing::MailIndexService, types::MailAccountRef, MailProviderRegistry},
};

#[derive(Debug, Clone)]
pub struct MailSyncReport {
    pub account_uuid: Uuid,
    pub pages: u32,
    pub indexed: u64,
    pub inserted: u64,
    pub updated: u64,
    pub has_more: bool,
    pub next_cursor: Option<String>,
}

#[derive(Clone)]
pub struct MailSyncService {
    db: DatabaseConnection,
    providers: MailProviderRegistry,
    index: MailIndexService,
}

impl MailSyncService {
    pub fn new(db: DatabaseConnection, providers: MailProviderRegistry, index: MailIndexService) -> Self {
        Self { db, providers, index }
    }

    /// Synchronizes a bounded number of pages and persists each cursor only
    /// after every message in the corresponding page has been indexed.
    pub async fn sync_account(
        &self,
        account_uuid: Uuid,
        context: &RequestContext,
        page_size: u16,
        max_pages: u32,
    ) -> Result<MailSyncReport, AppError> {
        let session = context.user_session.as_ref().ok_or(AppError::AccessRestricted)?;
        if context.portal_context.is_some() {
            return Err(AppError::AccessRestricted);
        }

        let account = mail_accounts::Entity::find_by_id(account_uuid)
            .one(&self.db).await?
            .ok_or_else(|| AppError::Validation("Mail account not found.".into()))?;
        if account.user_id != i32::try_from(session.user.id).unwrap_or(-1) {
            return Err(AppError::RecordRestricted);
        }

        let account_ref = MailAccountRef { uuid: account.uuid, provider_id: account.provider_id.clone() };
        let provider = self.providers.get(&account.provider_id)
            .ok_or_else(|| AppError::Integration(format!("Mail provider unavailable: {}", account.provider_id)))?;
        if !provider.supports_account(&account_ref) {
            return Err(AppError::Validation("Mail account does not belong to this provider.".into()));
        }

        let state_uuid = self.acquire_account_sync(account_uuid).await?;
        let result = self.run_sync(
            account_uuid, &account_ref, provider, context, state_uuid,
            page_size.clamp(1, 200), max_pages.clamp(1, 100),
        ).await;
        if let Err(error) = &result {
            let _ = self.mark_failed(state_uuid, &error.to_string()).await;
        }
        result
    }

    async fn run_sync(
        &self,
        account_uuid: Uuid,
        account: &MailAccountRef,
        provider: std::sync::Arc<dyn crate::mail::provider::MailProvider>,
        context: &RequestContext,
        state_uuid: Uuid,
        page_size: u16,
        max_pages: u32,
    ) -> Result<MailSyncReport, AppError> {
        let folders = provider.list_folders(account, context).await?;
        self.index.sync_folders(account_uuid, folders).await
            .map_err(|error| AppError::Database(error))?;

        let state = mail_sync_states::Entity::find_by_id(state_uuid)
            .one(&self.db).await?
            .ok_or_else(|| AppError::Validation("Mail sync state disappeared.".into()))?;
        let mut cursor = state.cursor.clone();
        let mut report = MailSyncReport {
            account_uuid, pages: 0, indexed: 0, inserted: 0, updated: 0,
            has_more: false, next_cursor: cursor.clone(),
        };

        while report.pages < max_pages {
            let batch = provider.fetch_sync_batch(account, cursor.as_deref(), page_size, context).await?;
            let mut indexed = 0_u64;
            let mut inserted = 0_u64;
            let mut updated = 0_u64;

            for message in batch.messages {
                let result = self.index.index_message(account_uuid, message).await?;
                indexed += 1;
                if result.inserted { inserted += 1; } else { updated += 1; }
            }

            if let Some(next_cursor) = batch.next_cursor.clone() {
                if cursor.as_deref() == Some(next_cursor.as_str()) && batch.has_more {
                    return Err(AppError::Integration("Mail provider did not advance its sync cursor.".into()));
                }
                self.save_cursor(state_uuid, &next_cursor).await?;
                cursor = Some(next_cursor);
            } else if batch.has_more {
                return Err(AppError::Integration("Mail provider returned another page without a sync cursor.".into()));
            }

            report.pages += 1;
            report.indexed += indexed;
            report.inserted += inserted;
            report.updated += updated;
            report.has_more = batch.has_more;
            report.next_cursor = cursor.clone();

            if !batch.has_more { break; }
        }

        self.mark_success(state_uuid).await?;
        Ok(report)
    }

    async fn acquire_account_sync(&self, account_uuid: Uuid) -> Result<Uuid, AppError> {
        let now = Utc::now().fixed_offset();
        let state = mail_sync_states::Entity::find()
            .filter(mail_sync_states::Column::AccountUuid.eq(account_uuid))
            .filter(mail_sync_states::Column::FolderUuid.is_null())
            .one(&self.db).await?;

        let state_uuid = if let Some(state) = state {
            state.uuid
        } else {
            let uuid = Uuid::new_v4();
            let active = mail_sync_states::ActiveModel {
                uuid: Set(uuid), account_uuid: Set(account_uuid), folder_uuid: Set(None),
                cursor: Set(None), history_cursor: Set(None), uid_validity: Set(None),
                uid_next: Set(None), status: Set("idle".into()), last_started_at: Set(None),
                last_success_at: Set(None), last_error: Set(None), updated_at: Set(now),
            };
            match active.insert(&self.db).await {
                Ok(_) => uuid,
                Err(_) => mail_sync_states::Entity::find()
                    .filter(mail_sync_states::Column::AccountUuid.eq(account_uuid))
                    .filter(mail_sync_states::Column::FolderUuid.is_null())
                    .one(&self.db).await?
                    .map(|state| state.uuid)
                    .ok_or_else(|| AppError::Validation("Unable to initialize mail sync state.".into()))?,
            }
        };

        let lease_expired = now - Duration::minutes(15);
        let result = mail_sync_states::Entity::update_many()
            .col_expr(mail_sync_states::Column::Status, Expr::value("syncing"))
            .col_expr(mail_sync_states::Column::LastStartedAt, Expr::value(Some(now)))
            .col_expr(mail_sync_states::Column::LastError, Expr::value(None::<String>))
            .col_expr(mail_sync_states::Column::UpdatedAt, Expr::value(now))
            .filter(mail_sync_states::Column::Uuid.eq(state_uuid))
            .filter(
                mail_sync_states::Column::Status.ne("syncing")
                    .or(mail_sync_states::Column::LastStartedAt.is_null())
                    .or(mail_sync_states::Column::LastStartedAt.lt(lease_expired))
            )
            .exec(&self.db).await?;
        if result.rows_affected == 0 {
            return Err(AppError::Integration("A synchronization is already running for this account.".into()));
        }
        Ok(state_uuid)
    }

    async fn save_cursor(&self, state_uuid: Uuid, cursor: &str) -> Result<(), AppError> {
        let state = mail_sync_states::Entity::find_by_id(state_uuid).one(&self.db).await?
            .ok_or_else(|| AppError::Validation("Mail sync state not found.".into()))?;
        let mut active: mail_sync_states::ActiveModel = state.into();
        let now = Utc::now().fixed_offset();
        active.cursor = Set(Some(cursor.to_owned()));
        // Refresh the lease while a long-running synchronization is progressing.
        active.last_started_at = Set(Some(now));
        active.updated_at = Set(now);
        active.update(&self.db).await?;
        Ok(())
    }

    async fn mark_success(&self, state_uuid: Uuid) -> Result<(), AppError> {
        let state = mail_sync_states::Entity::find_by_id(state_uuid).one(&self.db).await?
            .ok_or_else(|| AppError::Validation("Mail sync state not found.".into()))?;
        let account_uuid = state.account_uuid;
        let now = Utc::now().fixed_offset();
        let mut active: mail_sync_states::ActiveModel = state.into();
        active.status = Set("idle".into());
        active.last_success_at = Set(Some(now));
        active.last_error = Set(None);
        active.updated_at = Set(now);
        active.update(&self.db).await?;

        if let Some(account) = mail_accounts::Entity::find_by_id(account_uuid).one(&self.db).await? {
            let mut account_active: mail_accounts::ActiveModel = account.into();
            account_active.status = Set("connected".into());
            account_active.last_error = Set(None);
            account_active.last_synced_at = Set(Some(now));
            account_active.update(&self.db).await?;
        }
        Ok(())
    }

    async fn mark_failed(&self, state_uuid: Uuid, message: &str) -> Result<(), AppError> {
        let state = mail_sync_states::Entity::find_by_id(state_uuid).one(&self.db).await?
            .ok_or_else(|| AppError::Validation("Mail sync state not found.".into()))?;
        let account_uuid = state.account_uuid;
        let mut active: mail_sync_states::ActiveModel = state.into();
        let error = message.chars().take(2000).collect::<String>();
        active.status = Set("error".into());
        active.last_error = Set(Some(error.clone()));
        active.updated_at = Set(Utc::now().fixed_offset());
        active.update(&self.db).await?;

        if let Some(account) = mail_accounts::Entity::find_by_id(account_uuid).one(&self.db).await? {
            let mut account_active: mail_accounts::ActiveModel = account.into();
            account_active.status = Set("error".into());
            account_active.last_error = Set(Some(error));
            account_active.update(&self.db).await?;
        }
        Ok(())
    }
}
