//! Provider-independent mail synchronization orchestration.
use chrono::{Duration, Utc};
use sea_orm::{
    sea_query::Expr, ActiveModelTrait, ActiveValue::Set, ColumnTrait,
    DatabaseConnection, EntityTrait, PaginatorTrait, QueryFilter,
};
use serde::Serialize;
use std::sync::{Arc, OnceLock};
use tokio::sync::Semaphore;
use futures_util::{stream, StreamExt, TryStreamExt};
use uuid::Uuid;

use crate::{
    context::RequestContext,
    entities::{mail_accounts, mail_sync_states},
    error::AppError,
    mail::{indexing::MailIndexService, types::MailAccountRef, MailProviderRegistry},
};

const HEARTBEAT_INTERVAL_SECONDS: u64 = 10;
const HEARTBEAT_TIMEOUT_SECONDS: i64 = 60;

/// Concurrent PostgreSQL upserts per sync worker. Keep this bounded so a large
/// mailbox cannot exhaust the database connection pool.
fn indexing_concurrency() -> usize {
    std::env::var("TABLER_MAIL_INDEX_CONCURRENCY")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(8)
        .clamp(1, 32)
}

fn indexing_semaphore() -> Arc<Semaphore> {
    static SEMAPHORE: OnceLock<Arc<Semaphore>> = OnceLock::new();
    Arc::clone(SEMAPHORE.get_or_init(|| Arc::new(Semaphore::new(indexing_concurrency()))))
}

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

#[derive(Debug, Clone, Serialize)]
pub struct MailSyncStatus {
    pub uuid: Uuid,
    pub account_uuid: Uuid,
    pub status: String,
    pub processed_count: u64,
    pub metadata_processed_count: u64,
    pub content_processed_count: u64,
    pub page_count: u64,
    pub estimated_total: Option<u64>,
    pub current_phase: String,
    pub last_started_at: Option<chrono::DateTime<chrono::FixedOffset>>,
    pub last_ping_at: Option<chrono::DateTime<chrono::FixedOffset>>,
    pub last_success_at: Option<chrono::DateTime<chrono::FixedOffset>>,
    pub last_error: Option<String>,
}

impl From<mail_sync_states::Model> for MailSyncStatus {
    fn from(state: mail_sync_states::Model) -> Self {
        Self {
            uuid: state.uuid,
            account_uuid: state.account_uuid,
            status: state.status,
            processed_count: u64::try_from(state.processed_count).unwrap_or(0),
            metadata_processed_count: u64::try_from(state.metadata_processed_count).unwrap_or(0),
            content_processed_count: u64::try_from(state.content_processed_count).unwrap_or(0),
            page_count: u64::try_from(state.page_count).unwrap_or(0),
            estimated_total: state.estimated_total.and_then(|value| u64::try_from(value).ok()),
            current_phase: state.current_phase,
            last_started_at: state.last_started_at,
            last_ping_at: state.last_ping_at,
            last_success_at: state.last_success_at,
            last_error: state.last_error,
        }
    }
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

    /// Starts a detached worker and returns immediately. Progress is persisted in
    /// PostgreSQL and can be polled independently from the worker's HTTP request.
    pub async fn start_sync(
        &self,
        account_uuid: Uuid,
        context: &RequestContext,
    ) -> Result<MailSyncStatus, AppError> {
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

        let account_ref = MailAccountRef {
            uuid: account.uuid,
            provider_id: account.provider_id.clone(),
        };
        let provider = self.providers.get(&account.provider_id)
            .ok_or_else(|| AppError::Integration(format!("Mail provider unavailable: {}", account.provider_id)))?;
        if !provider.supports_account(&account_ref) {
            return Err(AppError::Validation("Mail account does not belong to this provider.".into()));
        }

        let existing_state = mail_sync_states::Entity::find()
            .filter(mail_sync_states::Column::AccountUuid.eq(account_uuid))
            .filter(mail_sync_states::Column::FolderUuid.is_null())
            .one(&self.db).await?;
        let should_estimate = provider.index_strategy() == crate::mail::provider::MailIndexStrategy::Full
            && existing_state.as_ref().is_none_or(|state| {
            state.cursor.as_deref().is_none_or(|cursor| cursor.starts_with("page|"))
        });
        // Estimates are best-effort: a quota error must never prevent the sync
        // worker from starting.
        let estimated_total = if should_estimate {
            provider.estimated_message_count(&account_ref, context).await.ok().flatten()
                .or_else(|| existing_state.as_ref().and_then(|state| state.estimated_total)
                    .and_then(|value| u64::try_from(value).ok()))
        } else {
            None
        };
        let state_uuid = self.acquire_account_sync(account_uuid, estimated_total).await?;
        let worker = self.clone();
        let worker_context = context.clone();
        let provider = Arc::clone(&provider);
        tokio::spawn(async move {
            let run = worker.run_sync(
                account_uuid,
                &account_ref,
                provider,
                &worker_context,
                state_uuid,
            );
            tokio::pin!(run);
            let mut heartbeat = tokio::time::interval(
                std::time::Duration::from_secs(HEARTBEAT_INTERVAL_SECONDS),
            );
            heartbeat.tick().await;

            let result = loop {
                tokio::select! {
                    result = &mut run => break result,
                    _ = heartbeat.tick() => {
                        if let Err(error) = worker.touch_heartbeat(state_uuid).await {
                            break Err(error);
                        }
                    }
                }
            };

            if let Err(error) = result {
                if let Err(mark_error) = worker.mark_failed(state_uuid, &error.to_string()).await {
                    eprintln!("Failed to persist mail sync error for {state_uuid}: {mark_error}");
                }
            }
        });

        self.get_status_for_owned_account(account_uuid, context).await
    }

    pub async fn get_status(
        &self,
        account_uuid: Uuid,
        context: &RequestContext,
    ) -> Result<MailSyncStatus, AppError> {
        self.get_status_for_owned_account(account_uuid, context).await
    }

    async fn get_status_for_owned_account(
        &self,
        account_uuid: Uuid,
        context: &RequestContext,
    ) -> Result<MailSyncStatus, AppError> {
        let session = context.user_session.as_ref().ok_or(AppError::AccessRestricted)?;
        if context.portal_context.is_some() {
            return Err(AppError::AccessRestricted);
        }
        let account = mail_accounts::Entity::find_by_id(account_uuid)
            .filter(mail_accounts::Column::UserId.eq(i32::try_from(session.user.id).unwrap_or(-1)))
            .one(&self.db).await?
            .ok_or(AppError::RecordRestricted)?;

        let state = mail_sync_states::Entity::find()
            .filter(mail_sync_states::Column::AccountUuid.eq(account.uuid))
            .filter(mail_sync_states::Column::FolderUuid.is_null())
            .one(&self.db).await?;

        let Some(mut state) = state else {
            return Ok(MailSyncStatus {
                uuid: Uuid::nil(),
                account_uuid,
                status: "idle".into(),
                processed_count: 0,
                metadata_processed_count: 0,
                content_processed_count: 0,
                page_count: 0,
                estimated_total: None,
                current_phase: "idle".into(),
                last_started_at: None,
                last_ping_at: None,
                last_success_at: None,
                last_error: None,
            });
        };

        if state.status == "syncing" {
            let stale_before = Utc::now().fixed_offset() - Duration::seconds(HEARTBEAT_TIMEOUT_SECONDS);
            if state.last_ping_at.is_none_or(|ping| ping < stale_before) {
                self.mark_failed(state.uuid, "Synchronization worker stopped responding (heartbeat timeout).").await?;
                state = mail_sync_states::Entity::find_by_id(state.uuid)
                    .one(&self.db).await?
                    .ok_or_else(|| AppError::Validation("Mail sync state not found.".into()))?;
            }
        }

        Ok(state.into())
    }

    async fn touch_heartbeat(&self, state_uuid: Uuid) -> Result<(), AppError> {
        let now = Utc::now().fixed_offset();
        mail_sync_states::Entity::update_many()
            .col_expr(mail_sync_states::Column::LastPingAt, Expr::value(Some(now)))
            .col_expr(mail_sync_states::Column::UpdatedAt, Expr::value(now))
            .filter(mail_sync_states::Column::Uuid.eq(state_uuid))
            .filter(mail_sync_states::Column::Status.eq("syncing"))
            .exec(&self.db).await?;
        Ok(())
    }

    async fn run_sync(
        &self,
        account_uuid: Uuid,
        account: &MailAccountRef,
        provider: Arc<dyn crate::mail::provider::MailProvider>,
        context: &RequestContext,
        state_uuid: Uuid,
    ) -> Result<MailSyncReport, AppError> {
        if provider.index_strategy() == crate::mail::provider::MailIndexStrategy::Native {
            // Native providers own listing, search and incremental change tracking.
            // Do not enumerate every message just to duplicate their searchable data.
            self.update_phase(state_uuid, "native").await?;
            self.mark_success(state_uuid).await?;
            return Ok(MailSyncReport {
                account_uuid,
                pages: 0,
                indexed: 0,
                inserted: 0,
                updated: 0,
                has_more: false,
                next_cursor: None,
            });
        }

        self.update_phase(state_uuid, "discovering").await?;
        let folders = provider.list_folders(account, context).await?;
        self.index.sync_folders(account_uuid, folders).await
            .map_err(AppError::Database)?;

        let state = mail_sync_states::Entity::find_by_id(state_uuid)
            .one(&self.db).await?
            .ok_or_else(|| AppError::Validation("Mail sync state disappeared.".into()))?;
        let mut cursor = state.cursor.clone();
        let mut report = MailSyncReport {
            account_uuid, pages: 0, indexed: 0, inserted: 0, updated: 0,
            has_more: false, next_cursor: cursor.clone(),
        };

        self.update_phase(state_uuid, "metadata").await?;
        let mut metadata_processed = 0_u64;
        let mut content_processed = 0_u64;
        // Some providers (notably IMAP) return complete MIME bodies during the
        // listing phase. Count those bodies here so the content bar reflects
        // actual indexed content instead of remaining at zero until phase two.
        loop {
            let batch = provider.fetch_sync_batch(account, cursor.as_deref(), 100, context).await?;
            let content_in_batch = batch.messages.iter().filter(|message| {
                message.body_text.is_some() || message.body_html.is_some() || !message.attachments.is_empty()
            }).count() as u64;
            let concurrency = indexing_concurrency();
            let semaphore = indexing_semaphore();
            let results = stream::iter(batch.messages.into_iter().map(|message| {
                let index = self.index.clone();
                let semaphore = semaphore.clone();
                async move {
                    let _permit = semaphore.acquire_owned().await
                        .map_err(|error| sea_orm::DbErr::Custom(format!("mail index semaphore closed: {error}")))?;
                    index.index_message(account_uuid, message).await
                }
            }))
            .buffer_unordered(concurrency)
            .try_collect::<Vec<_>>()
            .await
            .map_err(AppError::Database)?;

            let indexed = results.len() as u64;
            let inserted = results.iter().filter(|result| result.inserted).count() as u64;
            let updated = indexed.saturating_sub(inserted);

            if let Some(next_cursor) = batch.next_cursor.clone() {
                if cursor.as_deref() == Some(next_cursor.as_str()) && batch.has_more {
                    return Err(AppError::Integration("Mail provider did not advance its sync cursor.".into()));
                }
                cursor = Some(next_cursor);
            } else if batch.has_more {
                return Err(AppError::Integration("Mail provider returned another page without a sync cursor.".into()));
            }

            report.pages = report.pages.saturating_add(1);
            report.indexed += indexed;
            metadata_processed = metadata_processed.saturating_add(indexed);
            content_processed = content_processed.saturating_add(content_in_batch);
            report.inserted += inserted;
            report.updated += updated;
            report.has_more = batch.has_more;
            report.next_cursor = cursor.clone();

            self.save_progress(state_uuid, cursor.as_deref(), report.indexed, u64::from(report.pages)).await?;
            self.save_phase_counts(state_uuid, "metadata", metadata_processed, content_processed).await?;
            if !batch.has_more { break; }
        }

        // Once every message is discoverable/searchable, progressively fetch its
        // body in small batches. The UI can already use hybrid provider search.
        self.update_phase(state_uuid, "content").await?;
        loop {
            let ids = self.index.pending_content_ids(account_uuid, 25).await?;
            if ids.is_empty() { break; }
            let messages = provider.fetch_message_content(account, &ids, context).await?;
            if messages.is_empty() { break; }
            let concurrency = indexing_concurrency();
            let semaphore = indexing_semaphore();
            let results = stream::iter(messages.into_iter().map(|message| {
                let index = self.index.clone();
                let semaphore = semaphore.clone();
                async move {
                    let _permit = semaphore.acquire_owned().await
                        .map_err(|error| sea_orm::DbErr::Custom(format!("mail index semaphore closed: {error}")))?;
                    index.index_message(account_uuid, message).await
                }
            }))
            .buffer_unordered(concurrency)
            .try_collect::<Vec<_>>()
            .await
            .map_err(AppError::Database)?;
            let fetched = results.len() as u64;
            content_processed = content_processed.saturating_add(fetched);
            self.save_phase_counts(state_uuid, "content", metadata_processed, content_processed).await?;
        }

        self.mark_success(state_uuid).await?;
        Ok(report)
    }

    async fn acquire_account_sync(&self, account_uuid: Uuid, estimated_total: Option<u64>) -> Result<Uuid, AppError> {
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
                last_ping_at: Set(None), last_success_at: Set(None), last_error: Set(None),
                processed_count: Set(0), metadata_processed_count: Set(0), content_processed_count: Set(0), page_count: Set(0), estimated_total: Set(estimated_total.and_then(|v| i64::try_from(v).ok())), current_phase: Set("queued".into()), updated_at: Set(now),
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

        let stale_before = now - Duration::seconds(HEARTBEAT_TIMEOUT_SECONDS);
        let result = mail_sync_states::Entity::update_many()
            .col_expr(mail_sync_states::Column::Status, Expr::value("syncing"))
            .col_expr(mail_sync_states::Column::LastStartedAt, Expr::value(Some(now)))
            .col_expr(mail_sync_states::Column::LastPingAt, Expr::value(Some(now)))
            .col_expr(mail_sync_states::Column::ProcessedCount, Expr::value(0_i64))
            .col_expr(mail_sync_states::Column::MetadataProcessedCount, Expr::value(0_i64))
            .col_expr(mail_sync_states::Column::ContentProcessedCount, Expr::value(0_i64))
            .col_expr(mail_sync_states::Column::EstimatedTotal, Expr::value(estimated_total.and_then(|v| i64::try_from(v).ok())))
            .col_expr(mail_sync_states::Column::CurrentPhase, Expr::value("queued"))
            .col_expr(mail_sync_states::Column::PageCount, Expr::value(0_i64))
            .col_expr(mail_sync_states::Column::LastError, Expr::value(None::<String>))
            .col_expr(mail_sync_states::Column::UpdatedAt, Expr::value(now))
            .filter(mail_sync_states::Column::Uuid.eq(state_uuid))
            .filter(
                mail_sync_states::Column::Status.ne("syncing")
                    .or(mail_sync_states::Column::LastPingAt.is_null())
                    .or(mail_sync_states::Column::LastPingAt.lt(stale_before))
            )
            .exec(&self.db).await?;
        if result.rows_affected == 0 {
            return Err(AppError::Integration("A synchronization is already running for this account.".into()));
        }
        Ok(state_uuid)
    }

    async fn update_phase(&self, state_uuid: Uuid, phase: &str) -> Result<(), AppError> {
        let now = Utc::now().fixed_offset();
        mail_sync_states::Entity::update_many()
            .col_expr(mail_sync_states::Column::CurrentPhase, Expr::value(phase.to_owned()))
            .col_expr(mail_sync_states::Column::LastPingAt, Expr::value(Some(now)))
            .col_expr(mail_sync_states::Column::UpdatedAt, Expr::value(now))
            .filter(mail_sync_states::Column::Uuid.eq(state_uuid))
            .filter(mail_sync_states::Column::Status.eq("syncing"))
            .exec(&self.db).await?;
        Ok(())
    }

    async fn save_phase_counts(
        &self,
        state_uuid: Uuid,
        phase: &str,
        metadata_count: u64,
        content_count: u64,
    ) -> Result<(), AppError> {
        let now = Utc::now().fixed_offset();
        mail_sync_states::Entity::update_many()
            .col_expr(mail_sync_states::Column::CurrentPhase, Expr::value(phase.to_owned()))
            .col_expr(mail_sync_states::Column::MetadataProcessedCount, Expr::value(i64::try_from(metadata_count).unwrap_or(i64::MAX)))
            .col_expr(mail_sync_states::Column::ContentProcessedCount, Expr::value(i64::try_from(content_count).unwrap_or(i64::MAX)))
            .col_expr(mail_sync_states::Column::LastPingAt, Expr::value(Some(now)))
            .col_expr(mail_sync_states::Column::UpdatedAt, Expr::value(now))
            .filter(mail_sync_states::Column::Uuid.eq(state_uuid))
            .filter(mail_sync_states::Column::Status.eq("syncing"))
            .exec(&self.db).await?;
        Ok(())
    }

    async fn save_progress(
        &self,
        state_uuid: Uuid,
        cursor: Option<&str>,
        processed_count: u64,
        page_count: u64,
    ) -> Result<(), AppError> {
        let state = mail_sync_states::Entity::find_by_id(state_uuid).one(&self.db).await?
            .ok_or_else(|| AppError::Validation("Mail sync state not found.".into()))?;
        let mut active: mail_sync_states::ActiveModel = state.into();
        let now = Utc::now().fixed_offset();
        active.cursor = Set(cursor.map(str::to_owned));
        active.last_ping_at = Set(Some(now));
        active.processed_count = Set(i64::try_from(processed_count).unwrap_or(i64::MAX));
        active.page_count = Set(i64::try_from(page_count).unwrap_or(i64::MAX));
        active.current_phase = Set("indexing".into());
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
        active.status = Set("completed".into());
        active.current_phase = Set("completed".into());
        active.last_ping_at = Set(Some(now));
        active.last_success_at = Set(Some(now));
        active.last_error = Set(None);
        // Persist the real indexed totals, not the transient counters from the
        // last incremental run. The completed progress view must describe the
        // mailbox currently stored in PostgreSQL.
        let metadata_total = crate::entities::mail_messages::Entity::find()
            .filter(crate::entities::mail_messages::Column::AccountUuid.eq(account_uuid))
            .count(&self.db).await?;
        let content_total = crate::entities::mail_messages::Entity::find()
            .filter(crate::entities::mail_messages::Column::AccountUuid.eq(account_uuid))
            .filter(crate::entities::mail_messages::Column::ContentIndexed.eq(true))
            .count(&self.db).await?;
        active.processed_count = Set(i64::try_from(metadata_total).unwrap_or(i64::MAX));
        active.metadata_processed_count = Set(i64::try_from(metadata_total).unwrap_or(i64::MAX));
        active.content_processed_count = Set(i64::try_from(content_total).unwrap_or(i64::MAX));
        active.estimated_total = Set(Some(i64::try_from(metadata_total).unwrap_or(i64::MAX)));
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
        active.current_phase = Set("error".into());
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
