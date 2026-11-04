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

    // school
    #[error("school not found")]
    SchoolNotFound,

    // location
    // campus
    #[error("campus not found")]
    CampusNotFound,
    // building
    #[error("building not found")]
    BuildingNotFound,
    // classroom
    #[error("classroom not found")]
    ClassroomNotFound,

    // member
    // staff
    #[error("staff not found")]
    StaffNotFound,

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

    #[error("{0}")]
    Validation(String),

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

            // school
            Self::SchoolNotFound => StatusCode::NOT_FOUND,

            // campus
            Self::CampusNotFound => StatusCode::NOT_FOUND,
            // building
            Self::BuildingNotFound => StatusCode::NOT_FOUND,
            // classroom
            Self::ClassroomNotFound => StatusCode::NOT_FOUND,

            // staff
            Self::StaffNotFound => StatusCode::NOT_FOUND,

            Self::Validation(_) => StatusCode::BAD_REQUEST,

            // auth
            Self::InvalidCredentials => StatusCode::BAD_REQUEST,
            Self::PasswordHash => StatusCode::INTERNAL_SERVER_ERROR,
            Self::Token => StatusCode::INTERNAL_SERVER_ERROR,
            Self::InvalidToken => StatusCode::UNAUTHORIZED,
            Self::AccessRestricted => StatusCode::UNAUTHORIZED,

            // db
            Self::Database(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = self.status_code();

        if let AppError::Database(ref err) = self {
            println!("Database error: {}", err);
        }

        let body = Json(ErrorResponse {
            error: self.to_string(),
        });

        (status, body).into_response()
    }
}
