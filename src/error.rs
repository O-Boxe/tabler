use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    // user
    #[error("user not found")]
    UserNotFound,
    #[error("user with same email already exist")]
    UserWithSameEmail,
    #[error("email already exists")]
    EmailAlreadyExists,

    // role
    #[error("role not found")]
    RoleNotFound,
    #[error("module import not found")]
    ModuleImportNotFound,

    // auth
    #[error("invalid credentials")]
    InvalidCredentials,
    #[error("password hashing error")]
    PasswordHash,
    #[error("token error")]
    Token,
    #[error("invalid token")]
    InvalidToken,
    #[error("you are not connected")]
    AccessRestricted,
    #[error("you do not have access to this record")]
    RecordRestricted,
    #[error("Your account is disabled")]
    AccountDisabled,

    #[error("{0}")]
    Validation(String),

    #[error("integration error: {0}")]
    Integration(String),

    #[error("error with database")]
    Database(#[from] sea_orm::DbErr),
}

#[derive(Serialize)]
struct ErrorResponse {
    error: String,
}

impl AppError {
    fn status_code(&self) -> StatusCode {
        match self {
            // user
            Self::UserNotFound => StatusCode::NOT_FOUND,
            Self::UserWithSameEmail => StatusCode::CONFLICT,
            Self::EmailAlreadyExists => StatusCode::CONFLICT,
            
            Self::RoleNotFound => StatusCode::NOT_FOUND,
            Self::ModuleImportNotFound => StatusCode::NOT_FOUND,

            Self::Validation(_) => StatusCode::BAD_REQUEST,
            Self::Integration(_) => StatusCode::BAD_GATEWAY,

            // auth
            Self::InvalidCredentials => StatusCode::BAD_REQUEST,
            Self::PasswordHash => StatusCode::INTERNAL_SERVER_ERROR,
            Self::Token => StatusCode::INTERNAL_SERVER_ERROR,
            Self::InvalidToken => StatusCode::UNAUTHORIZED,
            Self::AccessRestricted => StatusCode::UNAUTHORIZED,
            Self::RecordRestricted => StatusCode::BAD_REQUEST,
            Self::AccountDisabled => StatusCode::BAD_REQUEST,

            // db
            Self::Database(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = self.status_code();

        if let AppError::Database(ref err) = self {
            eprintln!("[database-error] {err:#?}");
        }

        let body = Json(ErrorResponse {
            error: self.to_string(),
        });

        (status, body).into_response()
    }
}
