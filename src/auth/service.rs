use argon2::{Argon2, PasswordHash, PasswordVerifier};
use chrono::Utc;
use sea_orm::Set;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    auth::{
        dto::{SessionResponse, UserSessionResponse},
        repository::AuthRepository,
    },
    context::RequestContext,
    entities::sessions,
    error::AppError,
    users::{repository::SeaOrmUserRepository, service::UserService},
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

        let access = self.token_service.create_access_token(user.id, session_id)?;
        let refresh = self.token_service.create_refresh_token(user.id)?;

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

    pub async fn refresh(&self, refresh_token: &str) -> Result<LoginResponse, AppError> {
        let hash = hash_token(refresh_token);
        log_refresh_hash("received", &hash);

        // Vérifie la signature et l'expiration du JWT.
        let claims = match self.token_service.validate_refresh_token(refresh_token) {
            Ok(claims) => claims,
            Err(error) => {
                #[cfg(debug_assertions)]
                match self.repository.find_session_by_refresh_hash(&hash).await {
                    Ok(Some(session)) => {
                        log_refresh_hash("database current", &session.refresh_token_hash);
                    }
                    Ok(None) => log_refresh_hash("database lookup", "no matching session hash"),
                    Err(db_error) => {
                        eprintln!("[auth refresh] database diagnostic lookup failed: {db_error}");
                    }
                }

                return Err(error);
            }
        };

        let session = match self.repository.find_session_by_refresh_hash(&hash).await? {
            Some(session) => {
                log_refresh_hash("database current", &session.refresh_token_hash);
                session
            }
            None => {
                // Le token est valide (signature OK) mais ne correspond à aucune session active :
                // s'il correspond à l'ancien token d'une session, il a déjà été roté
                // => réutilisation, probable vol. On révoque la session.
                if let Some(stolen) = self
                    .repository
                    .find_session_by_previous_refresh_hash(&hash)
                    .await?
                {
                    log_refresh_hash("database current", &stolen.refresh_token_hash);
                    if let Some(previous_hash) = &stolen.previous_refresh_token_hash {
                        log_refresh_hash("database previous", previous_hash);
                    }
                    self.repository.revoke_session(stolen.id).await?;
                } else {
                    log_refresh_hash("database lookup", "no matching session hash");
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

        if session.user_id != claims.sub {
            return Err(AppError::InvalidToken);
        }

        let access = self
            .token_service
            .create_access_token(session.user_id, session.id)?;
        let refresh = self.token_service.create_refresh_token(session.user_id)?;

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

    pub async fn logout(&self, refresh_token: &str) -> Result<(), AppError> {
        let hash = hash_token(refresh_token);

        if let Some(session) = self.repository.find_session_by_refresh_hash(&hash).await? {
            self.repository.revoke_session(session.id).await?;
        }

        Ok(())
    }

    pub async fn get_session(&self, access_token: &str) -> Result<UserSessionResponse, AppError> {
        // Vérifie la signature et l'expiration (exp) de l'access token.
        let claims = self.token_service.validate_access_token(access_token)?;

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

        if session.user_id != claims.sub {
            return Err(AppError::InvalidToken);
        }

        Ok(UserSessionResponse {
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
        })
    }
}

#[cfg(debug_assertions)]
fn log_refresh_hash(label: &str, hash: &str) {
    eprintln!("[auth refresh] {label} hash: {hash}");
}

#[cfg(not(debug_assertions))]
fn log_refresh_hash(_label: &str, _hash: &str) {}

fn verify_password(password: &str, password_hash: &str) -> Result<bool, AppError> {
    let parsed_hash = PasswordHash::new(password_hash).map_err(|_| AppError::PasswordHash)?;

    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed_hash)
        .is_ok())
}