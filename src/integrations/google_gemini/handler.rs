use axum::{extract::{Extension, State}, Json};
use serde::Deserialize;
use uuid::Uuid;
use serde_json::Value;

use crate::{context::RequestContext, error::AppError, state::AppState};

#[derive(Debug, Deserialize)]
pub struct SaveApiKeyRequest {
    /// An empty or omitted key keeps the credential already stored.
    #[serde(default)]
    api_key: String,
}

pub async fn get_config(
    State(state): State<AppState>,
) -> Result<Json<Value>, AppError> {
    Ok(Json(state.google_gemini_service.config().await?))
}

pub async fn save_api_key(
    State(state): State<AppState>,
    Json(payload): Json<SaveApiKeyRequest>,
) -> Result<Json<Value>, AppError> {
    Ok(Json(
        state
            .google_gemini_service
            .save_api_key(&payload.api_key)
            .await?,
    ))
}

pub async fn list_models(
    State(state): State<AppState>,
) -> Result<Json<Vec<crate::integrations::google_gemini::service::GeminiModel>>, AppError> {
    Ok(Json(state.google_gemini_service.list_models().await?))
}

pub async fn test_connection(
    State(state): State<AppState>,
) -> Result<Json<Value>, AppError> {
    Ok(Json(state.google_gemini_service.test_connection().await?))
}

pub async fn generate_content(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Json(payload): Json<Value>,
) -> Result<Json<Value>, AppError> {
    let tools = crate::ai::registry::AiToolRegistry::default().with_mail_services(
        state.mail_service.clone(),
        state.mail_account_service.clone(),
        state.mail_search_service.clone(),
        state.mail_draft_service.clone(),
    );
    Ok(Json(state.google_gemini_service.generate_content(payload, &context, &tools).await?))
}

pub async fn delete_api_key(
    State(state): State<AppState>,
) -> Result<axum::http::StatusCode, AppError> {
    state.google_gemini_service.delete_api_key().await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
pub struct CreateConnectionRequest {
    pub name: String,
    pub api_key: String,
}

pub async fn list_connections(State(state): State<AppState>) -> Result<Json<Value>, AppError> {
    Ok(Json(serde_json::json!(state.google_gemini_service.list_connections().await?)))
}

pub async fn create_connection(
    State(state): State<AppState>,
    Json(payload): Json<CreateConnectionRequest>,
) -> Result<Json<Value>, AppError> {
    Ok(Json(state.google_gemini_service.create_connection(&payload.name, &payload.api_key).await?))
}

pub async fn test_connection_by_uuid(
    State(state): State<AppState>,
    axum::extract::Path(uuid): axum::extract::Path<Uuid>,
) -> Result<Json<Value>, AppError> {
    Ok(Json(state.google_gemini_service.test_connection_by_uuid(uuid).await?))
}

pub async fn set_default_connection(
    State(state): State<AppState>,
    axum::extract::Path(uuid): axum::extract::Path<Uuid>,
) -> Result<axum::http::StatusCode, AppError> {
    state.google_gemini_service.set_default_connection(uuid).await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

pub async fn delete_connection(
    State(state): State<AppState>,
    axum::extract::Path(uuid): axum::extract::Path<Uuid>,
) -> Result<axum::http::StatusCode, AppError> {
    state.google_gemini_service.delete_connection(uuid).await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}
