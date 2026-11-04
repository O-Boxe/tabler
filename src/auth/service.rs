use argon2::{Argon2, PasswordHash, PasswordVerifier};
use axum::Extension;
use chrono::{FixedOffset, Utc};
use sea_orm::Set;
use uuid::Uuid;

use crate::{
    auth::{
        dto::{SessionResponse, UserSessionResponse},
        repository::AuthRepository,
    }, context::RequestContext, entities::sessions, error::AppError, users::{dto::UserResponse, repository::SeaOrmUserRepository, service::UserService},
};

use super::{
    dto::{LoginRequest, LoginResponse},
    token::TokenService,
};

pub struct SessionContext {
    pub user_agent: Option<String>,
    pub os: Option<String>,
    pub browser: Option<String>,
    pub device: Option<String>,
    pub device_type: Option<String>,
    pub ip: Option<String>,
}

#[derive(Clone)]
pub struct AuthService<R> {
    repository: R,
    token_service: TokenService,
    user_service: UserService<SeaOrmUserRepository>,
}

impl<R> AuthService<R>
where
    R: AuthRepository,
{
    pub fn new(
        repository: R,
        token_service: TokenService,
        user_service: UserService<SeaOrmUserRepository>,
    ) -> Self {
        Self {
            repository,
            token_service,
            user_service,
        }
    }

    pub async fn login(
        &self,
        payload: LoginRequest,
        context: RequestContext,
    ) -> Result<LoginResponse, AppError> {
        println!("IP: {}", context.ip);
        println!(
            "UA: {:?}",
            context.user_agent.clone().unwrap_or("-".to_string())
        );

        let user = self
            .repository
            .find_user_by_email(&payload.email)
            .await?
            .ok_or_else(|| AppError::Validation("invalid email".to_string()))?;

        // Vérification du password ici.
        let is_valid = verify_password(&payload.password, &user.password_hash)?;

        if !is_valid {
            return Err(AppError::InvalidCredentials);
        }

        let access = self.token_service.create_access_token(user.id)?;

        let refresh = self.token_service.create_refresh_token(user.id)?;

        let session = sessions::ActiveModel {
            id: Set(Uuid::new_v4()),
            user_id: Set(user.id),

            user_agent: Set(context.user_agent),
            os: Set(context.os),
            browser: Set(context.browser),
            device: Set(context.device),
            device_type: Set(context.device_type),
            ip: Set(Some(context.ip)),

            access_token: Set(access.token.clone()),
            access_token_expires_at: Set(access.expires_at.fixed_offset()),

            refresh_token: Set(refresh.token.clone()),
            refresh_token_expires_at: Set(refresh.expires_at.fixed_offset()),

            revoked_at: Set(None),

            created_at: Set(Utc::now().fixed_offset()),
            updated_at: Set(Utc::now().fixed_offset()),
        };

        self.repository.create_session(session).await?;

        Ok(LoginResponse {
            access_token: access.token,
            refresh_token: refresh.token,
        })
    }

    pub async fn refresh(&self, refresh_token: &str) -> Result<LoginResponse, AppError> {
        let claims = self.token_service.validate_refresh_token(refresh_token)?;

        let session = self
            .repository
            .find_session_by_refresh_token(refresh_token)
            .await?
            .ok_or(AppError::InvalidToken)?;

        if session.revoked_at.is_some() {
            return Err(AppError::UserNotFound);
        }

        let now: chrono::prelude::DateTime<FixedOffset> = Utc::now().fixed_offset();

        if session.refresh_token_expires_at < now {
            return Err(AppError::UserNotFound);
        }

        if session.user_id != claims.sub {
            return Err(AppError::InvalidToken);
        }

        let access = self.token_service.create_access_token(session.user_id)?;

        let refresh = self.token_service.create_refresh_token(session.user_id)?;

        let mut session: sessions::ActiveModel = session.into();

        session.access_token = Set(access.token.clone());
        session.access_token_expires_at = Set(access.expires_at.into());

        session.refresh_token = Set(refresh.token.clone());

        session.refresh_token_expires_at = Set(refresh.expires_at.into());

        session.updated_at = Set(Utc::now().into());

        self.repository.update_session(session).await?;

        Ok(LoginResponse {
            access_token: access.token,
            refresh_token: refresh.token,
        })
    }

    pub async fn get_session(&self, access_token: &str) -> Result<UserSessionResponse, AppError> {
        let claims = self.token_service.validate_access_token(access_token)?;

        let session = self
            .repository
            .find_session_by_access_token(access_token)
            .await?
            .ok_or(AppError::InvalidToken)?;

        if session.revoked_at.is_some() {
            return Err(AppError::InvalidToken);
        }

        let now: chrono::prelude::DateTime<FixedOffset> = Utc::now().fixed_offset();

        if session.access_token_expires_at < now {
            return Err(AppError::InvalidToken);
        }

        if session.user_id != claims.sub {
            return Err(AppError::InvalidToken);
        }

        let user_session = UserSessionResponse {
            user: self.user_service.get_user(session.user_id).await?,
            session: SessionResponse {
                id: session.id,
                user_agent: session.user_agent,
                os: session.os,
                browser: session.browser,
                device: session.device,
                device_type: session.device_type,
                ip: session.ip,
            },
        };

        return Ok(user_session);
    }
}

fn verify_password(password: &str, password_hash: &str) -> Result<bool, AppError> {
    let parsed_hash = PasswordHash::new(password_hash).map_err(|_| AppError::PasswordHash)?;

    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed_hash)
        .is_ok())
}
