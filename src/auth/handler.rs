use axum::{Extension, Json, extract::State};

use crate::{auth::{dto::{LoginRequest, LoginResponse, RefreshRequest, UserSessionResponse}, repository::SeaOrmAuthRepository, service::AuthService}, context::RequestContext, error::AppError, state::AppState, users::dto::UserResponse};

pub async fn login(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Json(payload): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, AppError> {

    let response = state.auth.login(payload, context).await?;

    Ok(Json(response))
}

pub async fn refresh(
    State(state): State<AppState>,
    Json(payload): Json<RefreshRequest>,
) -> Result<Json<LoginResponse>, AppError> {

    let response = state.auth.refresh(&payload.refresh_token).await?;

    Ok(Json(response))
}
pub async fn get_session(
    Extension(context): Extension<RequestContext>,
) -> Result<Json<UserSessionResponse>, AppError> {
    Ok(Json(context.user_session.unwrap()))
}