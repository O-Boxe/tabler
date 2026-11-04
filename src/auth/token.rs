use chrono::{DateTime, Duration, Utc};
use jsonwebtoken::{
    decode,
    encode,
    DecodingKey,
    EncodingKey,
    Header,
    Validation,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AppError;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenType {
    Access,
    Refresh,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: i32,
    pub jti: Uuid,
    pub exp: usize,
    pub token_type: TokenType,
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
        user_id: i32,
    ) -> Result<IssuedToken, AppError> {
        self.create_token(
            user_id,
            TokenType::Access,
            Duration::minutes(15),
        )
    }

    pub fn create_refresh_token(
        &self,
        user_id: i32,
    ) -> Result<IssuedToken, AppError> {
        self.create_token(
            user_id,
            TokenType::Refresh,
            Duration::days(30),
        )
    }

    fn create_token(
        &self,
        user_id: i32,
        token_type: TokenType,
        duration: Duration,
    ) -> Result<IssuedToken, AppError> {
        let expires_at = Utc::now() + duration;
        let jti = Uuid::new_v4();

        let claims = Claims {
            sub: user_id,
            jti,
            exp: expires_at.timestamp() as usize,
            token_type,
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

    pub fn decode_token(
        &self,
        token: &str,
    ) -> Result<Claims, AppError> {
        let token_data = decode::<Claims>(
            token,
            &DecodingKey::from_secret(self.secret.as_bytes()),
            &Validation::default(),
        )
        .map_err(|_| AppError::InvalidToken)?;

        Ok(token_data.claims)
    }

    pub fn validate_refresh_token(
        &self,
        token: &str,
    ) -> Result<Claims, AppError> {
        let claims = self.decode_token(token)?;

        match claims.token_type {
            TokenType::Refresh => Ok(claims),
            TokenType::Access => Err(AppError::InvalidToken),
        }
    }
    pub fn validate_access_token(
        &self,
        token: &str,
    ) -> Result<Claims, AppError> {
        let claims = self.decode_token(token)?;

        match claims.token_type {
            TokenType::Access => Ok(claims),
            TokenType::Refresh => Err(AppError::InvalidToken),
        }
    }
}