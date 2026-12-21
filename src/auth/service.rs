use argon2::{Argon2, PasswordHash, PasswordVerifier};
use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseBackend, DatabaseConnection,
    EntityTrait, QueryFilter, Set, Statement,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    auth::{
        dto::{SessionResponse, UserSessionResponse},
        repository::AuthRepository,
    },
    context::RequestContext,
    entities::{portal_access_sessions, portal_record_access, sessions},
    error::AppError,
    users::{repository::SeaOrmUserRepository, service::UserService},
};

use super::{
    dto::{LoginRequest, LoginResponse},
    token::TokenService,
};

#[derive(Clone)]
pub struct AuthService<R> {
    repository: R,
    token_service: TokenService,
    user_service: UserService<SeaOrmUserRepository>,
    db: DatabaseConnection,
}

/// Hash SHA-256 d'un token. Suffisant pour un refresh token aléatoire/long
/// (pas besoin d'Argon2 comme pour un mot de passe).
fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

impl<R> AuthService<R>
where
    R: AuthRepository,
{
    pub fn new(
        repository: R,
        token_service: TokenService,
        user_service: UserService<SeaOrmUserRepository>,
        db: DatabaseConnection,
    ) -> Self {
        Self {
            repository,
            token_service,
            user_service,
            db,
        }
    }

    pub async fn login(
        &self,
        payload: LoginRequest,
        context: RequestContext,
    ) -> Result<LoginResponse, AppError> {
        if context.portal_access_uuid.is_some() {
            return Err(AppError::Validation(
                "portal authentication must use PortalAuthService".to_string(),
            ));
        }
        // tracing::debug!(ip = %context.ip, user_agent = ?context.user_agent, "login attempt");

        // Même erreur que le mot de passe incorrect : on ne révèle pas si l'email existe.
        let user = self
            .repository
            .find_user_by_email(&payload.email)
            .await?
            .ok_or(AppError::InvalidCredentials)?;

        let is_valid = verify_password(&payload.password, &user.password_hash)?;

        if !is_valid {
            return Err(AppError::InvalidCredentials);
        }

        // L'id de session est créé avant les tokens, car il est mis dans les claims de l'access token.
        let session_id = Uuid::new_v4();

        let access = self
            .token_service
            .create_access_token(i64::from(user.id), session_id, context.portal_access_uuid)?;
        let refresh = self
            .token_service
            .create_refresh_token(i64::from(user.id), context.portal_access_uuid)?;

        let now = Utc::now().fixed_offset();

        let session = sessions::ActiveModel {
            id: Set(session_id),
            user_id: Set(user.id),

            user_agent: Set(context.user_agent),
            os: Set(context.os),
            browser: Set(context.browser),
            device: Set(context.device),
            device_type: Set(context.device_type),
            ip: Set(Some(context.ip)),

            // On ne stocke que le hash du refresh token, jamais le token en clair.
            refresh_token_hash: Set(hash_token(&refresh.token)),
            previous_refresh_token_hash: Set(None),
            refresh_token_expires_at: Set(refresh.expires_at.fixed_offset()),

            revoked_at: Set(None),

            created_at: Set(now),
            updated_at: Set(now),
        };

        self.repository.create_session(session).await?;

        Ok(LoginResponse {
            access_token: access.token,
            refresh_token: refresh.token,
        })
    }

    pub(crate) async fn portal_login(
        &self,
        payload: LoginRequest,
        context: RequestContext,
    ) -> Result<LoginResponse, AppError> {
        let portal_access_uuid = context.portal_access_uuid.ok_or_else(|| {
            AppError::Validation("portal context is required".to_string())
        })?;
        let subject_record_id = self
            .verify_portal_record_access(portal_access_uuid, &payload.email)
            .await?;
        let portal_record = portal_record_access::Entity::find()
            .filter(portal_record_access::Column::PortalAccessUuid.eq(portal_access_uuid))
            .filter(portal_record_access::Column::RecordId.eq(subject_record_id))
            .one(&self.db)
            .await?
            .ok_or(AppError::InvalidCredentials)?;
        let password_hash = portal_record
            .password_hash
            .ok_or(AppError::InvalidCredentials)?;
        if !verify_password(&payload.password, &password_hash)? {
            return Err(AppError::InvalidCredentials);
        }

        let session_id = Uuid::new_v4();
        let access = self
            .token_service
            .create_access_token(subject_record_id, session_id, Some(portal_access_uuid))?;
        let refresh = self
            .token_service
            .create_refresh_token(subject_record_id, Some(portal_access_uuid))?;

        self.create_portal_session(
            session_id,
            portal_access_uuid,
            subject_record_id,
            &access.token,
            &access.expires_at,
            &refresh.token,
            &refresh.expires_at,
            &context,
        )
        .await?;

        Ok(LoginResponse {
            access_token: access.token,
            refresh_token: refresh.token,
        })
    }

    pub async fn refresh(
        &self,
        refresh_token: &str,
        portal_access: Option<Uuid>,
    ) -> Result<LoginResponse, AppError> {
        if let Some(portal_access_uuid) = portal_access {
            return self
                .refresh_portal_session(refresh_token, portal_access_uuid)
                .await;
        }

        let hash = hash_token(refresh_token);

        // Vérifie la signature et l'expiration du JWT.
        let claims = self.token_service.validate_refresh_token(refresh_token)?;

        if claims.portal_access != portal_access {
            return Err(AppError::InvalidToken);
        }

        let session = match self.repository.find_session_by_refresh_hash(&hash).await? {
            Some(session) => session,
            None => {
                // Le token est valide (signature OK) mais ne correspond à aucune session active :
                // s'il correspond à l'ancien token d'une session, il a déjà été roté
                // => réutilisation, probable vol. On révoque la session.
                if let Some(stolen) = self
                    .repository
                    .find_session_by_previous_refresh_hash(&hash)
                    .await?
                {
                    self.repository.revoke_session(stolen.id).await?;
                }

                return Err(AppError::InvalidToken);
            }
        };

        if session.revoked_at.is_some() {
            return Err(AppError::InvalidToken);
        }

        if session.refresh_token_expires_at < Utc::now().fixed_offset() {
            return Err(AppError::InvalidToken);
        }

        if i64::from(session.user_id) != claims.sub {
            return Err(AppError::InvalidToken);
        }

        let access = self
            .token_service
            .create_access_token(i64::from(session.user_id), session.id, portal_access)?;
        let refresh = self
            .token_service
            .create_refresh_token(i64::from(session.user_id), portal_access)?;

        let old_hash = session.refresh_token_hash.clone();

        let mut active: sessions::ActiveModel = session.into();

        // Rotation : l'ancien hash est conservé pour détecter une réutilisation.
        active.previous_refresh_token_hash = Set(Some(old_hash));
        active.refresh_token_hash = Set(hash_token(&refresh.token));
        active.refresh_token_expires_at = Set(refresh.expires_at.fixed_offset());
        active.updated_at = Set(Utc::now().fixed_offset());

        self.repository.update_session(active).await?;

        Ok(LoginResponse {
            access_token: access.token,
            refresh_token: refresh.token,
        })
    }

    pub async fn logout(
        &self,
        refresh_token: &str,
        portal_access: Option<Uuid>,
    ) -> Result<(), AppError> {
        if let Some(portal_access_uuid) = portal_access {
            let hash = hash_token(refresh_token);
            let claims = self.token_service.validate_refresh_token(refresh_token)?;
            if claims.portal_access != Some(portal_access_uuid) {
                return Err(AppError::InvalidToken);
            }

            if let Some(session) = portal_access_sessions::Entity::find()
                .filter(portal_access_sessions::Column::RefreshTokenHash.eq(hash))
                .filter(portal_access_sessions::Column::PortalAccessUuid.eq(portal_access_uuid))
                .one(&self.db)
                .await?
            {
                let mut active: portal_access_sessions::ActiveModel = session.into();
                active.revoked_at = Set(Some(Utc::now().fixed_offset()));
                active.updated_at = Set(Utc::now().fixed_offset());
                active.update(&self.db).await?;
            }
            return Ok(());
        }

        let hash = hash_token(refresh_token);

        let claims = self.token_service.validate_refresh_token(refresh_token)?;
        if claims.portal_access != portal_access {
            return Err(AppError::InvalidToken);
        }

        if let Some(session) = self.repository.find_session_by_refresh_hash(&hash).await? {
            self.repository.revoke_session(session.id).await?;
        }

        Ok(())
    }

    pub async fn get_session(
        &self,
        access_token: &str,
        portal_access: Option<Uuid>,
    ) -> Result<UserSessionResponse, AppError> {
        if let Some(portal_access_uuid) = portal_access {
            return self
                .get_portal_session(access_token, portal_access_uuid)
                .await;
        }

        // Vérifie la signature et l'expiration (exp) de l'access token.
        let claims = self.token_service.validate_access_token(access_token)?;

        if claims.portal_access != portal_access {
            return Err(AppError::InvalidToken);
        }

        // L'access token n'est plus stocké en base : on retrouve la session via le `sid` des claims.
        let session = self
            .repository
            .find_session_by_id(claims.sid)
            .await?
            .ok_or(AppError::InvalidToken)?;

        if session.revoked_at.is_some() {
            return Err(AppError::InvalidToken);
        }

        if session.refresh_token_expires_at < Utc::now().fixed_offset() {
            return Err(AppError::InvalidToken);
        }

        if i64::from(session.user_id) != claims.sub {
            return Err(AppError::InvalidToken);
        }

        Ok(UserSessionResponse {
            user: self.user_service.get_user(session.user_id).await?.into(),
            session: SessionResponse {
                id: session.id,
                user_agent: session.user_agent,
                os: session.os,
                browser: session.browser,
                device: session.device,
                device_type: session.device_type,
                ip: session.ip,
            },
        })
    }

    /// Find the authenticated subject record in the configured custom table.
    async fn verify_portal_record_access(
        &self,
        portal_access_uuid: Uuid,
        login: &str,
    ) -> Result<i64, AppError> {
        use crate::entities::{custom_table_fields, custom_tables, portal_access};
        let portal_access = portal_access::Entity::find_by_id(portal_access_uuid)
            .one(&self.db)
            .await?
            .ok_or(AppError::InvalidCredentials)?;
        let table = custom_tables::Entity::find_by_id(portal_access.table_uuid)
            .one(&self.db)
            .await?
            .ok_or(AppError::InvalidCredentials)?;
        let login_field = custom_table_fields::Entity::find_by_id(portal_access.login_field_uuid)
            .one(&self.db)
            .await?
            .ok_or(AppError::InvalidCredentials)?;
        let access_field = custom_table_fields::Entity::find_by_id(portal_access.access_field_uuid)
            .one(&self.db)
            .await?
            .ok_or(AppError::InvalidCredentials)?;

        if login_field.table_uuid != table.uuid
            || access_field.table_uuid != table.uuid
            || login_field.r#type != "text"
            || access_field.r#type != "boolean"
        {
            return Err(AppError::Validation(
                "portal access fields are not valid for this table".to_string(),
            ));
        }

        let table_name = sanitize_identifier(&format!("custom_table_{}", table.slug))?;
        let login_column = sanitize_identifier(&login_field.normalized_name)?;
        let access_column = sanitize_identifier(&access_field.normalized_name)?;
        let login_literal = login.replace('\'', "''");
        let sql = format!(
            "SELECT id, {access_column} FROM {table_name} WHERE {login_column} = '{login_literal}' LIMIT 1"
        );

        let record = self
            .db
            .query_one(Statement::from_string(DatabaseBackend::Postgres, sql))
            .await?;

        let Some(record) = record else {
            return Err(AppError::InvalidCredentials);
        };

        let has_access: bool = record.try_get("", &access_column).map_err(AppError::from)?;
        if !has_access {
            return Err(AppError::AccountDisabled);
        }

        let record_id: i64 = record.try_get("", "id").map_err(AppError::from)?;
        Ok(record_id)
    }

    async fn create_portal_session(
        &self,
        session_id: Uuid,
        portal_access_uuid: Uuid,
        subject_record_id: i64,
        access_token: &str,
        access_expires_at: &chrono::DateTime<Utc>,
        refresh_token: &str,
        refresh_expires_at: &chrono::DateTime<Utc>,
        context: &RequestContext,
    ) -> Result<(), AppError> {
        let now = Utc::now().fixed_offset();
        let signature = session_signature(context);
        portal_access_sessions::ActiveModel {
            uuid: Set(session_id),
            portal_access_uuid: Set(portal_access_uuid),
            subject_record_id: Set(subject_record_id),
            access_token_hash: Set(hash_token(access_token)),
            previous_access_token_hash: Set(None),
            access_token_expires_at: Set(access_expires_at.fixed_offset()),
            refresh_token_hash: Set(hash_token(refresh_token)),
            previous_refresh_token_hash: Set(None),
            refresh_token_expires_at: Set(refresh_expires_at.fixed_offset()),
            user_agent: Set(context.user_agent.clone()),
            os: Set(context.os.clone()),
            browser: Set(context.browser.clone()),
            device: Set(context.device.clone()),
            device_type: Set(context.device_type.clone()),
            ip: Set(Some(context.ip.clone())),
            initial_signature: Set(signature),
            last_seen_at: Set(now),
            revoked_at: Set(None),
            created_at: Set(now),
            updated_at: Set(now),
        }
        .insert(&self.db)
        .await?;

        Ok(())
    }

    async fn refresh_portal_session(
        &self,
        refresh_token: &str,
        portal_access_uuid: Uuid,
    ) -> Result<LoginResponse, AppError> {
        let claims = self.token_service.validate_refresh_token(refresh_token)?;
        if claims.portal_access != Some(portal_access_uuid) {
            return Err(AppError::InvalidToken);
        }

        let hash = hash_token(refresh_token);
        let session = portal_access_sessions::Entity::find()
            .filter(portal_access_sessions::Column::RefreshTokenHash.eq(hash.clone()))
            .filter(portal_access_sessions::Column::PortalAccessUuid.eq(portal_access_uuid))
            .one(&self.db)
            .await?;
        let Some(session) = session else {
            if let Some(stolen) = portal_access_sessions::Entity::find()
                .filter(portal_access_sessions::Column::PreviousRefreshTokenHash.eq(hash))
                .filter(portal_access_sessions::Column::PortalAccessUuid.eq(portal_access_uuid))
                .one(&self.db)
                .await?
            {
                let mut active: portal_access_sessions::ActiveModel = stolen.into();
                active.revoked_at = Set(Some(Utc::now().fixed_offset()));
                active.updated_at = Set(Utc::now().fixed_offset());
                active.update(&self.db).await?;
            }
            return Err(AppError::InvalidToken);
        };

        if session.revoked_at.is_some()
            || session.refresh_token_expires_at < Utc::now().fixed_offset()
        {
            return Err(AppError::InvalidToken);
        }

        self.verify_portal_record_is_still_allowed(
            portal_access_uuid,
            session.subject_record_id,
        )
        .await?;

        let access = self
            .token_service
            .create_access_token(session.subject_record_id, session.uuid, Some(portal_access_uuid))?;
        let refresh = self
            .token_service
            .create_refresh_token(session.subject_record_id, Some(portal_access_uuid))?;
        let now = Utc::now().fixed_offset();
        let old_access_hash = session.access_token_hash.clone();
        let old_refresh_hash = session.refresh_token_hash.clone();
        let mut active: portal_access_sessions::ActiveModel = session.into();
        active.previous_access_token_hash = Set(Some(old_access_hash));
        active.access_token_hash = Set(hash_token(&access.token));
        active.access_token_expires_at = Set(access.expires_at.fixed_offset());
        active.previous_refresh_token_hash = Set(Some(old_refresh_hash));
        active.refresh_token_hash = Set(hash_token(&refresh.token));
        active.refresh_token_expires_at = Set(refresh.expires_at.fixed_offset());
        active.updated_at = Set(now);
        active.last_seen_at = Set(now);
        active.update(&self.db).await?;

        Ok(LoginResponse {
            access_token: access.token,
            refresh_token: refresh.token,
        })
    }

    async fn get_portal_session(
        &self,
        access_token: &str,
        portal_access_uuid: Uuid,
    ) -> Result<UserSessionResponse, AppError> {
        let claims = self.token_service.validate_access_token(access_token)?;
        if claims.portal_access != Some(portal_access_uuid) {
            return Err(AppError::InvalidToken);
        }

        let session = portal_access_sessions::Entity::find_by_id(claims.sid)
            .filter(portal_access_sessions::Column::PortalAccessUuid.eq(portal_access_uuid))
            .one(&self.db)
            .await?
            .ok_or(AppError::InvalidToken)?;
        if session.revoked_at.is_some()
            || session.access_token_expires_at < Utc::now().fixed_offset()
            || session.access_token_hash != hash_token(access_token)
        {
            return Err(AppError::InvalidToken);
        }

        self.verify_portal_record_is_still_allowed(
            portal_access_uuid,
            session.subject_record_id,
        )
        .await?;

        Ok(UserSessionResponse {
            user: self
                .get_portal_record_identity(portal_access_uuid, session.subject_record_id)
                .await?,
            session: SessionResponse {
                id: session.uuid,
                user_agent: session.user_agent,
                os: session.os,
                browser: session.browser,
                device: session.device,
                device_type: session.device_type,
                ip: session.ip,
            },
        })
    }

    async fn get_portal_record_identity(
        &self,
        portal_access_uuid: Uuid,
        subject_record_id: i64,
    ) -> Result<crate::auth::dto::SessionUserResponse, AppError> {
        use crate::entities::{custom_table_fields, custom_tables, portal_access};

        let portal_access = portal_access::Entity::find_by_id(portal_access_uuid)
            .one(&self.db)
            .await?
            .ok_or(AppError::InvalidToken)?;
        let table = custom_tables::Entity::find_by_id(portal_access.table_uuid)
            .one(&self.db)
            .await?
            .ok_or(AppError::InvalidToken)?;

        let fields = custom_table_fields::Entity::find()
            .filter(custom_table_fields::Column::Uuid.is_in([
                portal_access.firstname_field_uuid,
                portal_access.lastname_field_uuid,
                portal_access.email_field_uuid,
            ]))
            .all(&self.db)
            .await?;

        let find_field = |field_uuid: Uuid| {
            fields
                .iter()
                .find(|field| field.uuid == field_uuid && field.table_uuid == table.uuid)
                .map(|field| field.normalized_name.as_str())
                .ok_or(AppError::InvalidToken)
        };

        let firstname_column = sanitize_identifier(find_field(portal_access.firstname_field_uuid)?)?;
        let lastname_column = sanitize_identifier(find_field(portal_access.lastname_field_uuid)?)?;
        let email_column = sanitize_identifier(find_field(portal_access.email_field_uuid)?)?;
        let table_name = sanitize_identifier(&format!("custom_table_{}", table.slug))?;
        let sql = format!(
            "SELECT {firstname_column} AS firstname, {lastname_column} AS lastname, {email_column} AS email FROM {table_name} WHERE id = {subject_record_id} LIMIT 1"
        );

        let record = self
            .db
            .query_one(Statement::from_string(DatabaseBackend::Postgres, sql))
            .await?
            .ok_or(AppError::InvalidToken)?;

        Ok(crate::auth::dto::SessionUserResponse {
            id: subject_record_id,
            firstname: record.try_get("", "firstname").map_err(AppError::from)?,
            lastname: record.try_get("", "lastname").map_err(AppError::from)?,
            email: record.try_get("", "email").map_err(AppError::from)?,
        })
    }

    async fn verify_portal_record_is_still_allowed(
        &self,
        portal_access_uuid: Uuid,
        subject_record_id: i64,
    ) -> Result<(), AppError> {
        use crate::entities::{custom_table_fields, custom_tables, portal_access};

        let portal_access = portal_access::Entity::find_by_id(portal_access_uuid)
            .one(&self.db)
            .await?
            .ok_or(AppError::InvalidToken)?;
        let table = custom_tables::Entity::find_by_id(portal_access.table_uuid)
            .one(&self.db)
            .await?
            .ok_or(AppError::InvalidToken)?;
        let access_field = custom_table_fields::Entity::find_by_id(portal_access.access_field_uuid)
            .one(&self.db)
            .await?
            .ok_or(AppError::InvalidToken)?;
        let table_name = sanitize_identifier(&format!("custom_table_{}", table.slug))?;
        let access_column = sanitize_identifier(&access_field.normalized_name)?;
        let sql = format!(
            "SELECT id FROM {table_name} WHERE id = {subject_record_id} AND {access_column} IS TRUE LIMIT 1"
        );

        self.db
            .query_one(Statement::from_string(DatabaseBackend::Postgres, sql))
            .await?
            .ok_or(AppError::InvalidToken)?;

        Ok(())
    }
}

fn session_signature(context: &RequestContext) -> String {
    hash_token(&format!(
        "{}|{}|{}|{}|{}|{}",
        context.user_agent.as_deref().unwrap_or_default(),
        context.os.as_deref().unwrap_or_default(),
        context.browser.as_deref().unwrap_or_default(),
        context.device.as_deref().unwrap_or_default(),
        context.device_type.as_deref().unwrap_or_default(),
        context.ip,
    ))
}

fn sanitize_identifier(identifier: &str) -> Result<String, AppError> {
    if identifier.is_empty()
        || !identifier
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
    {
        return Err(AppError::Validation(
            "invalid custom table identifier".to_string(),
        ));
    }

    Ok(identifier.to_string())
}

fn verify_password(password: &str, password_hash: &str) -> Result<bool, AppError> {
    let parsed_hash = PasswordHash::new(password_hash).map_err(|_| AppError::PasswordHash)?;

    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed_hash)
        .is_ok())
}
