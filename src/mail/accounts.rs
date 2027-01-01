//! User-scoped mail account management and encrypted credential storage.
use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, EntityTrait,
    QueryFilter, QueryOrder,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::{
    context::RequestContext,
    entities::mail_accounts,
    error::AppError,
};

#[derive(Debug, Clone, Serialize)]
pub struct MailAccountSummary {
    pub uuid: Uuid,
    pub provider_id: String,
    pub name: String,
    pub email: String,
    pub config: Value,
    pub status: String,
    pub last_error: Option<String>,
    pub last_synced_at: Option<chrono::DateTime<chrono::FixedOffset>>,
    pub created_at: chrono::DateTime<chrono::FixedOffset>,
    pub updated_at: chrono::DateTime<chrono::FixedOffset>,
}

impl From<mail_accounts::Model> for MailAccountSummary {
    fn from(row: mail_accounts::Model) -> Self {
        Self {
            uuid: row.uuid,
            provider_id: row.provider_id,
            name: row.name,
            email: row.email,
            config: row.config,
            status: row.status,
            last_error: row.last_error,
            last_synced_at: row.last_synced_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateMailAccount {
    pub provider_id: String,
    pub name: String,
    pub email: String,
    pub credentials: Value,
    #[serde(default)]
    pub config: Value,
}

#[derive(Clone)]
pub struct MailAccountService {
    db: DatabaseConnection,
}

impl MailAccountService {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }

    fn user_id(context: &RequestContext) -> Result<i32, AppError> {
        if context.portal_context.is_some() {
            return Err(AppError::AccessRestricted);
        }
        let session = context.user_session.as_ref().ok_or(AppError::AccessRestricted)?;
        i32::try_from(session.user.id).map_err(|_| AppError::AccessRestricted)
    }

    fn encryption_key() -> Result<[u8; 32], AppError> {
        let encoded = std::env::var("TABLER_ENCRYPTION_KEY").map_err(|_| {
            AppError::Integration("TABLER_ENCRYPTION_KEY is required to store mail credentials".into())
        })?;
        let bytes = STANDARD.decode(encoded).map_err(|_| {
            AppError::Integration("TABLER_ENCRYPTION_KEY must be a base64-encoded 32-byte key".into())
        })?;
        bytes.try_into().map_err(|_| {
            AppError::Integration("TABLER_ENCRYPTION_KEY must decode to exactly 32 bytes".into())
        })
    }

    fn encrypt_credentials(credentials: &Value) -> Result<String, AppError> {
        let plaintext = serde_json::to_vec(credentials)
            .map_err(|_| AppError::Validation("Mail credentials are not valid JSON.".into()))?;
        let cipher = Aes256Gcm::new_from_slice(&Self::encryption_key()?)
            .map_err(|_| AppError::Integration("invalid encryption key".into()))?;
        let nonce_id = Uuid::new_v4();
        let nonce = Nonce::from_slice(&nonce_id.as_bytes()[..12]);
        let encrypted = cipher.encrypt(nonce, plaintext.as_ref())
            .map_err(|_| AppError::Integration("could not encrypt mail credentials".into()))?;
        let mut payload = nonce.to_vec();
        payload.extend(encrypted);
        Ok(STANDARD.encode(payload))
    }

    fn decrypt_credentials(value: &str) -> Result<Value, AppError> {
        let payload = STANDARD.decode(value)
            .map_err(|_| AppError::Integration("stored mail credentials are invalid".into()))?;
        if payload.len() < 13 {
            return Err(AppError::Integration("stored mail credentials are invalid".into()));
        }
        let cipher = Aes256Gcm::new_from_slice(&Self::encryption_key()?)
            .map_err(|_| AppError::Integration("invalid encryption key".into()))?;
        let plaintext = cipher.decrypt(Nonce::from_slice(&payload[..12]), &payload[12..])
            .map_err(|_| AppError::Integration("could not decrypt mail credentials; check TABLER_ENCRYPTION_KEY".into()))?;
        serde_json::from_slice(&plaintext)
            .map_err(|_| AppError::Integration("decrypted mail credentials are not valid JSON".into()))
    }

    pub async fn list(&self, context: &RequestContext) -> Result<Vec<MailAccountSummary>, AppError> {
        let user_id = Self::user_id(context)?;
        let rows = mail_accounts::Entity::find()
            .filter(mail_accounts::Column::UserId.eq(user_id))
            .order_by_desc(mail_accounts::Column::CreatedAt)
            .all(&self.db).await?;
        Ok(rows.into_iter().map(MailAccountSummary::from).collect())
    }

    pub async fn get(&self, account_uuid: Uuid, context: &RequestContext) -> Result<MailAccountSummary, AppError> {
        let user_id = Self::user_id(context)?;
        let row = self.owned_account(account_uuid, user_id).await?;
        Ok(row.into())
    }

    pub async fn create(&self, input: CreateMailAccount, context: &RequestContext) -> Result<MailAccountSummary, AppError> {
        let user_id = Self::user_id(context)?;
        let provider_id = input.provider_id.trim().to_ascii_lowercase();
        let name = input.name.trim();
        let email = input.email.trim().to_ascii_lowercase();

        if provider_id.is_empty() || provider_id.len() > 80
            || !provider_id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        {
            return Err(AppError::Validation("Invalid mail provider identifier.".into()));
        }
        if name.is_empty() || name.len() > 160 {
            return Err(AppError::Validation("Account name must contain between 1 and 160 characters.".into()));
        }
        if email.is_empty() || email.len() > 320 || !email.contains('@') {
            return Err(AppError::Validation("A valid email address is required.".into()));
        }
        if !input.credentials.is_object() || input.credentials.as_object().is_some_and(|v| v.is_empty()) {
            return Err(AppError::Validation("Mail credentials must be a non-empty JSON object.".into()));
        }

        let duplicate = mail_accounts::Entity::find()
            .filter(mail_accounts::Column::UserId.eq(user_id))
            .filter(mail_accounts::Column::ProviderId.eq(provider_id.clone()))
            .filter(mail_accounts::Column::Email.eq(email.clone()))
            .one(&self.db).await?;
        if duplicate.is_some() {
            return Err(AppError::Validation("This mail account is already connected.".into()));
        }

        let now = Utc::now().fixed_offset();
        let row = mail_accounts::ActiveModel {
            uuid: Set(Uuid::new_v4()),
            user_id: Set(user_id),
            provider_id: Set(provider_id),
            name: Set(name.to_owned()),
            email: Set(email),
            encrypted_credentials: Set(Self::encrypt_credentials(&input.credentials)?),
            config: Set(if input.config.is_object() { input.config } else { Value::Object(Default::default()) }),
            status: Set("pending".into()),
            last_error: Set(None),
            last_synced_at: Set(None),
            created_at: Set(now),
            updated_at: Set(now),
        }.insert(&self.db).await?;

        Ok(row.into())
    }

    /// Creates an OAuth account or refreshes the credentials of an already
    /// connected account. Re-consenting is required when provider scopes change.
    pub async fn connect_oauth(
        &self,
        input: CreateMailAccount,
        context: &RequestContext,
    ) -> Result<MailAccountSummary, AppError> {
        let user_id = Self::user_id(context)?;
        let provider_id = input.provider_id.trim().to_ascii_lowercase();
        let email = input.email.trim().to_ascii_lowercase();
        if !input.credentials.is_object() || input.credentials.as_object().is_some_and(|value| value.is_empty()) {
            return Err(AppError::Validation("Mail credentials must be a non-empty JSON object.".into()));
        }

        let existing = mail_accounts::Entity::find()
            .filter(mail_accounts::Column::UserId.eq(user_id))
            .filter(mail_accounts::Column::ProviderId.eq(provider_id))
            .filter(mail_accounts::Column::Email.eq(email))
            .one(&self.db).await?;

        if let Some(existing) = existing {
            let mut active: mail_accounts::ActiveModel = existing.into();
            active.name = Set(input.name.trim().to_owned());
            active.encrypted_credentials = Set(Self::encrypt_credentials(&input.credentials)?);
            active.config = Set(if input.config.is_object() { input.config } else { Value::Object(Default::default()) });
            active.status = Set("pending".into());
            active.last_error = Set(None);
            active.updated_at = Set(Utc::now().fixed_offset());
            return Ok(active.update(&self.db).await?.into());
        }

        self.create(input, context).await
    }

    pub async fn update_credentials(
        &self,
        account_uuid: Uuid,
        credentials: Value,
        context: &RequestContext,
    ) -> Result<MailAccountSummary, AppError> {
        let user_id = Self::user_id(context)?;
        if !credentials.is_object() || credentials.as_object().is_some_and(|v| v.is_empty()) {
            return Err(AppError::Validation("Mail credentials must be a non-empty JSON object.".into()));
        }
        let row = self.owned_account(account_uuid, user_id).await?;
        let mut active: mail_accounts::ActiveModel = row.into();
        active.encrypted_credentials = Set(Self::encrypt_credentials(&credentials)?);
        active.status = Set("pending".into());
        active.last_error = Set(None);
        active.updated_at = Set(Utc::now().fixed_offset());
        Ok(active.update(&self.db).await?.into())
    }

    pub async fn delete(&self, account_uuid: Uuid, context: &RequestContext) -> Result<(), AppError> {
        let user_id = Self::user_id(context)?;
        self.owned_account(account_uuid, user_id).await?;
        mail_accounts::Entity::delete_by_id(account_uuid).exec(&self.db).await?;
        Ok(())
    }

    /// Internal adapter access. Credentials are decrypted only after ownership is checked.
    pub async fn credentials(
        &self,
        account_uuid: Uuid,
        context: &RequestContext,
    ) -> Result<Value, AppError> {
        let user_id = Self::user_id(context)?;
        let row = self.owned_account(account_uuid, user_id).await?;
        Self::decrypt_credentials(&row.encrypted_credentials)
    }

    async fn owned_account(&self, account_uuid: Uuid, user_id: i32) -> Result<mail_accounts::Model, AppError> {
        mail_accounts::Entity::find_by_id(account_uuid)
            .filter(mail_accounts::Column::UserId.eq(user_id))
            .one(&self.db).await?
            .ok_or(AppError::RecordRestricted)
    }
}
