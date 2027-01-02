//! Persists provider-normalized messages into the local PostgreSQL mail index.
use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, EntityTrait,
    QueryFilter, QueryOrder, QuerySelect, TransactionTrait,
};
use uuid::Uuid;
use crate::mail::types::MailFolder;

use crate::entities::{
    mail_attachments, mail_folders, mail_message_folders, mail_messages,
    mail_participants,
};
use super::normalizer::{normalize_email, NormalizedMailMessage};

#[derive(Clone)]
pub struct MailIndexService {
    db: DatabaseConnection,
}

#[derive(Debug, Clone, Copy)]
pub struct MailIndexResult {
    pub message_uuid: Uuid,
    pub inserted: bool,
}

impl MailIndexService {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }

    /// Synchronizes provider folders before messages are indexed so folder
    /// relationships can be resolved during message upserts.
    pub async fn sync_folders(
        &self,
        account_uuid: Uuid,
        folders: Vec<MailFolder>,
    ) -> Result<(), sea_orm::DbErr> {
        for folder in folders {
            let existing = mail_folders::Entity::find()
                .filter(mail_folders::Column::AccountUuid.eq(account_uuid))
                .filter(mail_folders::Column::ProviderFolderId.eq(folder.id.clone()))
                .one(&self.db).await?;
            let now = Utc::now().fixed_offset();
            let unread_count = folder.unread_count.and_then(|value| i64::try_from(value).ok());
            let total_count = folder.total_count.and_then(|value| i64::try_from(value).ok());
            if let Some(existing) = existing {
                let mut active: mail_folders::ActiveModel = existing.into();
                active.name = Set(folder.name);
                active.path = Set(folder.path);
                active.kind = Set(folder.kind);
                active.unread_count = Set(unread_count);
                active.total_count = Set(total_count);
                active.updated_at = Set(now);
                active.update(&self.db).await?;
            } else {
                mail_folders::ActiveModel {
                    uuid: Set(Uuid::new_v4()),
                    account_uuid: Set(account_uuid),
                    provider_folder_id: Set(folder.id),
                    name: Set(folder.name),
                    path: Set(folder.path),
                    kind: Set(folder.kind),
                    unread_count: Set(unread_count),
                    total_count: Set(total_count),
                    attributes: Set(serde_json::json!({}).into()),
                    created_at: Set(now),
                    updated_at: Set(now),
                }.insert(&self.db).await?;
            }
        }
        Ok(())
    }

    /// Lists a small oldest-first batch of messages whose body has not been fetched.
    pub async fn pending_content_ids(
        &self,
        account_uuid: Uuid,
        limit: u64,
    ) -> Result<Vec<String>, sea_orm::DbErr> {
        Ok(mail_messages::Entity::find()
            .filter(mail_messages::Column::AccountUuid.eq(account_uuid))
            .filter(mail_messages::Column::ContentIndexed.eq(false))
            .order_by_asc(mail_messages::Column::ReceivedAt)
            .limit(limit)
            .all(&self.db)
            .await?
            .into_iter()
            .map(|message| message.provider_message_id)
            .collect())
    }

    /// Inserts or updates a message atomically. Re-indexing the same provider
    /// message is safe and replaces its participant, attachment and folder links.
    pub async fn index_message(
        &self,
        account_uuid: Uuid,
        message: NormalizedMailMessage,
    ) -> Result<MailIndexResult, sea_orm::DbErr> {
        if message.provider_message_id.trim().is_empty() {
            return Err(sea_orm::DbErr::Custom("provider_message_id cannot be empty".into()));
        }

        let txn = self.db.begin().await?;
        let existing = mail_messages::Entity::find()
            .filter(mail_messages::Column::AccountUuid.eq(account_uuid))
            .filter(mail_messages::Column::ProviderMessageId.eq(message.provider_message_id.clone()))
            .one(&txn)
            .await?;
        let inserted = existing.is_none();
        let metadata_only = message.body_text.is_none() && message.body_html.is_none() && message.attachments.is_empty();
        let message_uuid = existing.as_ref().map(|model| model.uuid).unwrap_or_else(Uuid::new_v4);

        let from_name = message.from.as_ref().and_then(|a| a.name.clone());
        let from_address = message.from.as_ref().map(|a| a.email.clone());
        let snippet = message.snippet.clone().or_else(|| {
            message.body_text.as_deref().map(|body| {
                let compact = body.split_whitespace().collect::<Vec<_>>().join(" ");
                compact.chars().take(240).collect()
            })
        });
        let received_at = message.received_at.clone();
        let sent_at = message.sent_at.clone();

        let active = mail_messages::ActiveModel {
            uuid: Set(message_uuid),
            account_uuid: Set(account_uuid),
            provider_message_id: Set(message.provider_message_id.clone()),
            provider_thread_id: Set(message.provider_thread_id.clone()),
            internet_message_id: Set(message.internet_message_id.clone()),
            subject: Set(message.subject.clone()),
            from_name: Set(from_name),
            from_address: Set(from_address),
            body_text: Set(if metadata_only { existing.as_ref().and_then(|model| model.body_text.clone()) } else { message.body_text.clone() }),
            body_html: Set(if metadata_only { existing.as_ref().and_then(|model| model.body_html.clone()) } else { message.body_html.clone() }),
            snippet: Set(snippet),
            received_at: Set(received_at),
            sent_at: Set(sent_at),
            is_read: Set(message.is_read),
            is_starred: Set(message.is_starred),
            is_important: Set(message.is_important),
            has_attachments: Set(if metadata_only { existing.as_ref().is_some_and(|model| model.has_attachments) } else { !message.attachments.is_empty() }),
            content_indexed: Set(if metadata_only { existing.as_ref().is_some_and(|model| model.content_indexed) } else { true }),
            headers: Set(message.headers.clone().into()),
            indexed_at: Set(Utc::now().fixed_offset()),
            created_at: existing_created_at(&txn, message_uuid, inserted).await?,
            updated_at: Set(Utc::now().fixed_offset()),
        };
        if inserted {
            active.insert(&txn).await?;
        } else {
            active.update(&txn).await?;
        }

        mail_participants::Entity::delete_many()
            .filter(mail_participants::Column::MessageUuid.eq(message_uuid))
            .exec(&txn).await?;
        if !metadata_only {
            // Keep attachment UUIDs and cached storage keys stable across re-indexes.
            // Otherwise every Gmail history update would invalidate already downloaded files.
            let existing_attachments = mail_attachments::Entity::find()
                .filter(mail_attachments::Column::MessageUuid.eq(message_uuid))
                .all(&txn).await?;
            let mut existing_by_provider_id = std::collections::HashMap::new();
            for attachment in existing_attachments {
                if let Some(provider_id) = attachment.provider_attachment_id.clone() {
                    existing_by_provider_id.insert(provider_id, attachment);
                }
            }
            let mut retained_attachment_uuids = Vec::new();
            for attachment in &message.attachments {
                if let Some(provider_id) = attachment.provider_attachment_id.as_ref() {
                    if let Some(existing) = existing_by_provider_id.remove(provider_id) {
                        retained_attachment_uuids.push(existing.uuid);
                        let mut active: mail_attachments::ActiveModel = existing.into();
                        active.filename = Set(attachment.filename.clone());
                        active.mime_type = Set(attachment.mime_type.clone());
                        active.size_bytes = Set(attachment.size_bytes);
                        active.content_id = Set(attachment.content_id.clone());
                        active.is_inline = Set(attachment.is_inline);
                        active.metadata = Set(attachment.metadata.clone().into());
                        active.update(&txn).await?;
                        continue;
                    }
                }
                let attachment_uuid = Uuid::new_v4();
                retained_attachment_uuids.push(attachment_uuid);
                mail_attachments::ActiveModel {
                    uuid: Set(attachment_uuid),
                    message_uuid: Set(message_uuid),
                    provider_attachment_id: Set(attachment.provider_attachment_id.clone()),
                    filename: Set(attachment.filename.clone()),
                    mime_type: Set(attachment.mime_type.clone()),
                    size_bytes: Set(attachment.size_bytes),
                    storage_key: Set(None),
                    content_id: Set(attachment.content_id.clone()),
                    is_inline: Set(attachment.is_inline),
                    metadata: Set(attachment.metadata.clone().into()),
                }.insert(&txn).await?;
            }
            let stale_attachments = mail_attachments::Entity::delete_many()
                .filter(mail_attachments::Column::MessageUuid.eq(message_uuid));
            if retained_attachment_uuids.is_empty() {
                stale_attachments.exec(&txn).await?;
            } else {
                stale_attachments
                    .filter(mail_attachments::Column::Uuid.is_not_in(retained_attachment_uuids))
                    .exec(&txn).await?;
            }
        }

        mail_message_folders::Entity::delete_many()
            .filter(mail_message_folders::Column::MessageUuid.eq(message_uuid))
            .exec(&txn).await?;

        for participant in message.participants() {
            mail_participants::ActiveModel {
                uuid: Set(Uuid::new_v4()),
                message_uuid: Set(message_uuid),
                role: Set(participant.role.as_str().to_owned()),
                email: Set(participant.address.email.clone()),
                name: Set(participant.address.name.clone()),
                normalized_email: Set(normalize_email(&participant.address.email)),
            }.insert(&txn).await?;
        }

        for provider_folder_id in &message.folder_provider_ids {
            if let Some(folder) = mail_folders::Entity::find()
                .filter(mail_folders::Column::AccountUuid.eq(account_uuid))
                .filter(mail_folders::Column::ProviderFolderId.eq(provider_folder_id.clone()))
                .one(&txn).await?
            {
                mail_message_folders::ActiveModel {
                    message_uuid: Set(message_uuid),
                    folder_uuid: Set(folder.uuid),
                }.insert(&txn).await?;
            }
        }

        txn.commit().await?;
        Ok(MailIndexResult { message_uuid, inserted })
    }
}

// Preserve the original creation timestamp on updates without exposing a
// second read path to callers.
async fn existing_created_at(
    txn: &sea_orm::DatabaseTransaction,
    message_uuid: Uuid,
    inserted: bool,
) -> Result<sea_orm::ActiveValue<sea_orm::prelude::DateTimeWithTimeZone>, sea_orm::DbErr> {
    if inserted {
        Ok(Set(Utc::now().fixed_offset()))
    } else {
        let model = mail_messages::Entity::find_by_id(message_uuid).one(txn).await?
            .ok_or_else(|| sea_orm::DbErr::RecordNotFound("mail message disappeared during indexing".into()))?;
        Ok(Set(model.created_at))
    }
}
