use argon2::{password_hash::PasswordHasher, Argon2};
use chrono::{Duration, Utc};
use rand_core::{OsRng, RngCore};
use sea_orm::{ActiveModelTrait, ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, Set};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    auth::{dto::{LoginRequest, LoginResponse, UserSessionResponse}, service::AuthService},
    context::RequestContext,
    entities::{custom_table_fields, custom_tables, portal_access, portal_record_access},
    error::AppError,
    portal_auth::dto::PortalInvitationResponse,
};

#[derive(Clone)]
pub struct PortalAuthService<R> {
    auth: AuthService<R>,
    db: sea_orm::DatabaseConnection,
}

impl<R> PortalAuthService<R>
where
    R: crate::auth::repository::AuthRepository + Clone,
{
    pub fn new(auth: AuthService<R>, db: sea_orm::DatabaseConnection) -> Self {
        Self { auth, db }
    }

    pub async fn login(&self, payload: LoginRequest, context: RequestContext) -> Result<LoginResponse, AppError> {
        if context.portal_access_uuid.is_none() {
            return Err(AppError::Validation("portal context is required".to_string()));
        }
        self.auth.portal_login(payload, context).await
    }

    pub async fn refresh(&self, refresh_token: &str, portal_access_uuid: Uuid) -> Result<LoginResponse, AppError> {
        self.auth.refresh(refresh_token, Some(portal_access_uuid)).await
    }

    pub async fn logout(&self, refresh_token: &str, portal_access_uuid: Uuid) -> Result<(), AppError> {
        self.auth.logout(refresh_token, Some(portal_access_uuid)).await
    }

    pub async fn get_session(&self, access_token: &str, portal_access_uuid: Uuid) -> Result<UserSessionResponse, AppError> {
        self.auth.get_session(access_token, Some(portal_access_uuid)).await
    }

    pub async fn invite_record(&self, portal_access_uuid: Uuid, record_id: i64) -> Result<PortalInvitationResponse, AppError> {
        self.ensure_record_is_allowed(portal_access_uuid, record_id).await?;

        let creation_code = generate_creation_code();
        let now = Utc::now().fixed_offset();
        let expires_at = now + Duration::hours(24);
        let uuid = Uuid::new_v4();
        let existing = portal_record_access::Entity::find()
            .filter(portal_record_access::Column::PortalAccessUuid.eq(portal_access_uuid))
            .filter(portal_record_access::Column::RecordId.eq(record_id))
            .one(&self.db)
            .await?;

        let invitation_uuid = if let Some(existing) = existing {
            let invitation_uuid = existing.uuid;
            let mut active: portal_record_access::ActiveModel = existing.into();
            active.creation_code_hash = Set(hash_code(&creation_code));
            active.creation_code_expires_at = Set(expires_at);
            active.creation_code_used_at = Set(None);
            active.revoked_at = Set(None);
            active.updated_at = Set(now);
            active.update(&self.db).await?;
            invitation_uuid
        } else {
            portal_record_access::ActiveModel {
                uuid: Set(uuid),
                portal_access_uuid: Set(portal_access_uuid),
                record_id: Set(record_id),
                password_hash: Set(None),
                creation_code_hash: Set(hash_code(&creation_code)),
                creation_code_expires_at: Set(expires_at),
                creation_code_used_at: Set(None),
                revoked_at: Set(None),
                created_at: Set(now),
                updated_at: Set(now),
            }
            .insert(&self.db)
            .await?;
            uuid
        };

        Ok(PortalInvitationResponse { uuid: invitation_uuid, portal_access_uuid, record_id, creation_code, expires_at })
    }

    pub async fn create_password(&self, portal_access_uuid: Uuid, identifier: &str, creation_code: &str, password: &str) -> Result<(), AppError> {
        if password.len() < 8 {
            return Err(AppError::Validation("password must contain at least 8 characters".to_string()));
        }
        let record_id = self
            .find_record_id_by_identifier(portal_access_uuid, identifier)
            .await?;
        let access = portal_record_access::Entity::find()
            .filter(portal_record_access::Column::PortalAccessUuid.eq(portal_access_uuid))
            .filter(portal_record_access::Column::RecordId.eq(record_id))
            .one(&self.db)
            .await?
            .ok_or(AppError::InvalidToken)?;
        let now = Utc::now().fixed_offset();
        if access.revoked_at.is_some() || access.creation_code_used_at.is_some()
            || access.creation_code_expires_at < now
            || access.creation_code_hash != hash_code(creation_code)
        {
            return Err(AppError::InvalidToken);
        }
        self.ensure_record_is_allowed(portal_access_uuid, record_id).await?;
        let password_hash = Argon2::default()
            .hash_password(password.as_bytes())
            .map_err(|_| AppError::PasswordHash)?
            .to_string();
        let mut active: portal_record_access::ActiveModel = access.into();
        active.password_hash = Set(Some(password_hash));
        active.creation_code_used_at = Set(Some(now));
        active.updated_at = Set(now);
        active.update(&self.db).await?;
        Ok(())
    }

    async fn find_record_id_by_identifier(
        &self,
        portal_access_uuid: Uuid,
        identifier: &str,
    ) -> Result<i64, AppError> {
        let portal_access = portal_access::Entity::find_by_id(portal_access_uuid)
            .one(&self.db)
            .await?
            .ok_or(AppError::InvalidToken)?;
        let table = custom_tables::Entity::find_by_id(portal_access.table_uuid)
            .one(&self.db)
            .await?
            .ok_or(AppError::InvalidToken)?;
        let login_field = custom_table_fields::Entity::find_by_id(portal_access.login_field_uuid)
            .one(&self.db)
            .await?
            .ok_or(AppError::InvalidToken)?;

        if login_field.table_uuid != table.uuid || login_field.r#type != "text" {
            return Err(AppError::Validation(
                "portal login field is not valid for this table".to_string(),
            ));
        }

        let table_name = safe_identifier(&format!("custom_table_{}", table.slug))?;
        let login_column = safe_identifier(&login_field.normalized_name)?;
        let identifier_literal = identifier.replace('\'', "''");
        let sql = format!(
            "SELECT id FROM {table_name} WHERE {login_column} = '{identifier_literal}' LIMIT 1"
        );

        let record = self
            .db
            .query_one(sea_orm::Statement::from_string(
                sea_orm::DatabaseBackend::Postgres,
                sql,
            ))
            .await?
            .ok_or(AppError::InvalidToken)?;

        record.try_get("", "id").map_err(AppError::from)
    }

    async fn ensure_record_is_allowed(&self, portal_access_uuid: Uuid, record_id: i64) -> Result<(), AppError> {
        let access = portal_access::Entity::find_by_id(portal_access_uuid)
            .one(&self.db).await?
            .ok_or(AppError::Validation("portal access not found".to_string()))?;
        let table = custom_tables::Entity::find_by_id(access.table_uuid)
            .one(&self.db).await?
            .ok_or(AppError::Validation("custom table not found".to_string()))?;
        let access_field = custom_table_fields::Entity::find_by_id(access.access_field_uuid)
            .one(&self.db).await?
            .ok_or(AppError::Validation("access field not found".to_string()))?;
        let table_name = safe_identifier(&format!("custom_table_{}", table.slug))?;
        let access_column = safe_identifier(&access_field.normalized_name)?;
        let sql = format!("SELECT id FROM {table_name} WHERE id = {record_id} AND {access_column} IS TRUE LIMIT 1");
        ConnectionTrait::query_one(
            &self.db,
            sea_orm::Statement::from_string(sea_orm::DatabaseBackend::Postgres, sql),
        )
            .await?.ok_or(AppError::InvalidCredentials)?;
        Ok(())
    }
}

fn generate_creation_code() -> String {
    let mut bytes = [0_u8; 32];
    OsRng.fill_bytes(&mut bytes);
    hex::encode(bytes)
}

fn hash_code(code: &str) -> String { hex::encode(Sha256::digest(code.as_bytes())) }

fn safe_identifier(value: &str) -> Result<String, AppError> {
    if value.is_empty() || !value.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(AppError::Validation("invalid custom table identifier".to_string()));
    }
    Ok(value.to_string())
}
