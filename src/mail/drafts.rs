//! User-scoped persistent email drafts.
use chrono::Utc;
use sea_orm::{ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder};
use serde_json::Value;
use uuid::Uuid;
use crate::{context::RequestContext, entities::mail_drafts, error::AppError, mail::{MailAccountService, MailSendRequest}};

#[derive(Clone)]
pub struct MailDraftService {
    db: DatabaseConnection,
    accounts: MailAccountService,
}

impl MailDraftService {
    pub fn new(db: DatabaseConnection, accounts: MailAccountService) -> Self { Self { db, accounts } }

    pub async fn list(&self, account_uuid: Uuid, context: &RequestContext) -> Result<Vec<mail_drafts::Model>, AppError> {
        self.accounts.get(account_uuid, context).await?;
        Ok(mail_drafts::Entity::find()
            .filter(mail_drafts::Column::AccountUuid.eq(account_uuid))
            .order_by_desc(mail_drafts::Column::UpdatedAt)
            .all(&self.db).await?)
    }

    pub async fn get(&self, account_uuid: Uuid, draft_uuid: Uuid, context: &RequestContext) -> Result<mail_drafts::Model, AppError> {
        self.accounts.get(account_uuid, context).await?;
        mail_drafts::Entity::find_by_id(draft_uuid)
            .filter(mail_drafts::Column::AccountUuid.eq(account_uuid))
            .one(&self.db).await?
            .ok_or(AppError::RecordRestricted)
    }

    pub async fn save(&self, account_uuid: Uuid, draft_uuid: Option<Uuid>, request: MailSendRequest, context: &RequestContext) -> Result<mail_drafts::Model, AppError> {
        self.accounts.get(account_uuid, context).await?;
        let payload: Value = serde_json::to_value(request)
            .map_err(|error| AppError::Validation(format!("Invalid draft: {error}")))?;
        let now = Utc::now().fixed_offset();
        if let Some(uuid) = draft_uuid {
            let existing = self.get(account_uuid, uuid, context).await?;
            let mut active: mail_drafts::ActiveModel = existing.into();
            active.payload = Set(payload.into());
            active.updated_at = Set(now);
            Ok(active.update(&self.db).await?)
        } else {
            Ok(mail_drafts::ActiveModel {
                uuid: Set(Uuid::new_v4()),
                account_uuid: Set(account_uuid),
                payload: Set(payload.into()),
                created_at: Set(now),
                updated_at: Set(now),
            }.insert(&self.db).await?)
        }
    }

    pub async fn delete(&self, account_uuid: Uuid, draft_uuid: Uuid, context: &RequestContext) -> Result<(), AppError> {
        self.get(account_uuid, draft_uuid, context).await?;
        mail_drafts::Entity::delete_by_id(draft_uuid).exec(&self.db).await?;
        Ok(())
    }

    pub async fn take(&self, account_uuid: Uuid, draft_uuid: Uuid, context: &RequestContext) -> Result<MailSendRequest, AppError> {
        let row = self.get(account_uuid, draft_uuid, context).await?;
        serde_json::from_value(row.payload.into())
            .map_err(|error| AppError::Integration(format!("Stored email draft is invalid: {error}")))
    }
}
