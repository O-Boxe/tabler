use axum::{
    extract::{Extension, Path, Query, State},
    http::StatusCode,
    Json,
};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::{context::RequestContext, error::AppError, state::AppState};
use super::{accounts::{CreateMailAccount, MailAccountSummary}, types::MailMessageQuery};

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

pub async fn list_providers(
    State(state): State<AppState>,
) -> Json<Vec<crate::mail::MailProviderInfo>> {
    Json(state.mail_service.providers())
}

pub async fn test_account(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(uuid): Path<Uuid>,
) -> Result<Json<crate::mail::MailConnectionTest>, AppError> {
    let account = state.mail_account_service.get(uuid, &context).await?;
    let account_ref = crate::mail::MailAccountRef {
        uuid: account.uuid,
        provider_id: account.provider_id,
    };
    Ok(Json(state.mail_service.test_connection(&account_ref, &context).await?))
}

pub async fn list_account_folders(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(uuid): Path<Uuid>,
) -> Result<Json<Vec<crate::mail::MailFolder>>, AppError> {
    let account = state.mail_account_service.get(uuid, &context).await?;
    let account_ref = crate::mail::MailAccountRef {
        uuid: account.uuid,
        provider_id: account.provider_id,
    };
    Ok(Json(state.mail_service.folders(&account_ref, &context).await?))
}

pub async fn sync_account(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(uuid): Path<Uuid>,
) -> Result<Json<serde_json::Value>, AppError> {
    let report = state.mail_sync_service.sync_account(uuid, &context, 100, 10).await?;
    Ok(Json(serde_json::json!({
        "account_uuid": report.account_uuid,
        "pages": report.pages,
        "indexed": report.indexed,
        "inserted": report.inserted,
        "updated": report.updated,
        "has_more": report.has_more,
        "next_cursor": report.next_cursor,
    })))
}


/// Lists/searches messages from the local PostgreSQL index. Account ownership is
/// checked before any indexed data is returned.
pub async fn list_account_messages(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(uuid): Path<Uuid>,
    Query(query): Query<MailMessageQuery>,
) -> Result<Json<crate::mail::MailMessagePage>, AppError> {
    state.mail_account_service.get(uuid, &context).await?;
    let page = state.mail_search_service.search(uuid, query).await?;
    Ok(Json(page))
}
