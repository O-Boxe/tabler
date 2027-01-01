use axum::{
    extract::{Extension, Path, State},
    http::StatusCode,
    Json,
};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::{context::RequestContext, error::AppError, state::AppState};
use super::accounts::{CreateMailAccount, MailAccountSummary};

#[derive(Debug, Deserialize)]
pub struct UpdateMailCredentialsRequest {
    pub credentials: Value,
}

pub async fn list_accounts(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
) -> Result<Json<Vec<MailAccountSummary>>, AppError> {
    Ok(Json(state.mail_account_service.list(&context).await?))
}

pub async fn get_account(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(uuid): Path<Uuid>,
) -> Result<Json<MailAccountSummary>, AppError> {
    Ok(Json(state.mail_account_service.get(uuid, &context).await?))
}

pub async fn create_account(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Json(payload): Json<CreateMailAccount>,
) -> Result<(StatusCode, Json<MailAccountSummary>), AppError> {
    Ok((StatusCode::CREATED, Json(state.mail_account_service.create(payload, &context).await?)))
}

pub async fn update_credentials(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(uuid): Path<Uuid>,
    Json(payload): Json<UpdateMailCredentialsRequest>,
) -> Result<Json<MailAccountSummary>, AppError> {
    Ok(Json(state.mail_account_service.update_credentials(uuid, payload.credentials, &context).await?))
}

pub async fn delete_account(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(uuid): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    state.mail_account_service.delete(uuid, &context).await?;
    Ok(StatusCode::NO_CONTENT)
}
