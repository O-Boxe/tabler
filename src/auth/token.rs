use chrono::{DateTime, Duration, Utc};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AppError;

/// Durées de vie, partagées avec le handler pour que les cookies aient le même Max-Age.
pub const ACCESS_TOKEN_TTL_SECS: i64 = 15 * 60;
pub const REFRESH_TOKEN_TTL_SECS: i64 = 30 * 24 * 60 * 60;
const TOKEN_VERSION: u8 = 2;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenType {
    Access,
    Refresh,
}

/// Claims bruts tels qu'ils sont encodés dans le JWT.
/// `sid` n'est présent que dans les access tokens.
#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub version: u8,
    pub sub: i64,
    pub jti: Uuid,
    pub exp: usize,
    pub token_type: TokenType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sid: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub portal_access: Option<Uuid>,
}

/// Claims d'un access token validé : `sid` (id de session) est garanti présent.
#[derive(Debug, Clone)]
pub struct AccessClaims {
    pub sub: i64,
    pub sid: Uuid,
    pub jti: Uuid,
    pub exp: usize,
    pub portal_access: Option<Uuid>,
}

/// Claims d'un refresh token validé.
#[derive(Debug, Clone)]
pub struct RefreshClaims {
    pub sub: i64,
    pub jti: Uuid,
    pub exp: usize,
    pub portal_access: Option<Uuid>,
}

#[derive(Clone)]
pub struct IssuedToken {
    pub token: String,
    pub jti: Uuid,
    pub expires_at: DateTime<Utc>,
}

#[derive(Clone)]
pub struct TokenService {
    secret: String,
}

impl TokenService {
    pub fn new(secret: impl Into<String>) -> Self {
        Self {
            secret: secret.into(),
        }
    }

    pub fn create_access_token(
        &self,
        user_id: i64,
        session_id: Uuid,
        portal_access: Option<Uuid>,
    ) -> Result<IssuedToken, AppError> {
        self.create_token(
            user_id,
            TokenType::Access,
            Some(session_id),
            portal_access,
            Duration::seconds(ACCESS_TOKEN_TTL_SECS),
        )
    }

    pub fn create_refresh_token(
        &self,
        user_id: i64,
        portal_access: Option<Uuid>,
    ) -> Result<IssuedToken, AppError> {
        self.create_token(
            user_id,
            TokenType::Refresh,
            None,
            portal_access,
            Duration::seconds(REFRESH_TOKEN_TTL_SECS),
        )
    }

    fn create_token(
        &self,
        user_id: i64,
        token_type: TokenType,
        session_id: Option<Uuid>,
        portal_access: Option<Uuid>,
        duration: Duration,
    ) -> Result<IssuedToken, AppError> {
        let expires_at = Utc::now() + duration;
        // jti unique : deux tokens créés dans la même seconde pour le même user restent différents.
        let jti = Uuid::new_v4();

        let claims = Claims {
            version: TOKEN_VERSION,
            sub: user_id,
            jti,
            exp: expires_at.timestamp() as usize,
            token_type,
            sid: session_id,
            portal_access,
        };

        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(self.secret.as_bytes()),
        )
        .map_err(|_| AppError::Token)?;

        Ok(IssuedToken {
            token,
            jti,
            expires_at,
        })
    }

    pub fn decode_token(&self, token: &str) -> Result<Claims, AppError> {
        // Algorithme imposé et pas de tolérance sur l'expiration.
        let mut validation = Validation::new(Algorithm::HS256);
        validation.leeway = 0;

        let token_data = decode::<Claims>(
            token,
            &DecodingKey::from_secret(self.secret.as_bytes()),
            &validation,
        )
        .map_err(|_| AppError::InvalidToken)?;

        if token_data.claims.version != TOKEN_VERSION {
            return Err(AppError::InvalidToken);
        }

        Ok(token_data.claims)
    }

    pub fn validate_refresh_token(&self, token: &str) -> Result<RefreshClaims, AppError> {
        let claims = self.decode_token(token)?;

        match claims.token_type {
            TokenType::Refresh => Ok(RefreshClaims {
                sub: claims.sub,
                jti: claims.jti,
                exp: claims.exp,
                portal_access: claims.portal_access,
            }),
            TokenType::Access => Err(AppError::InvalidToken),
        }
    }

    pub fn validate_access_token(&self, token: &str) -> Result<AccessClaims, AppError> {
        let claims = self.decode_token(token)?;

        match claims.token_type {
            TokenType::Access => Ok(AccessClaims {
                sub: claims.sub,
                // Un access token sans `sid` (ancien format) est refusé.
                sid: claims.sid.ok_or(AppError::InvalidToken)?,
                jti: claims.jti,
                exp: claims.exp,
                portal_access: claims.portal_access,
            }),
            TokenType::Refresh => Err(AppError::InvalidToken),
        }
    }
}
