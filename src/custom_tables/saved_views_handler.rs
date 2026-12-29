use axum::{extract::{Path, State}, Json};
use serde::Deserialize;
use uuid::Uuid;
use crate::{entities::custom_table_saved_views, error::AppError, state::AppState};

#[derive(Deserialize)]
pub struct CreateSavedViewRequest { pub view_type: String, pub name: String, #[serde(default)] pub config: serde_json::Value }

#[derive(Deserialize, Default)]
pub struct UpdateSavedViewRequest { pub view_type: Option<String>, pub name: Option<String>, pub config: Option<serde_json::Value> }

pub async fn list_saved_views(State(state): State<AppState>, Path(table_uuid): Path<Uuid>) -> Result<Json<Vec<custom_table_saved_views::Model>>, AppError> {
    Ok(Json(state.custom_table_saved_view_service.list(table_uuid).await?))
}
pub async fn get_saved_view(State(state): State<AppState>, Path((table_uuid, uuid)): Path<(Uuid, Uuid)>) -> Result<Json<custom_table_saved_views::Model>, AppError> {
    Ok(Json(state.custom_table_saved_view_service.get(table_uuid, uuid).await?))
}
pub async fn create_saved_view(State(state): State<AppState>, Path(table_uuid): Path<Uuid>, Json(payload): Json<CreateSavedViewRequest>) -> Result<Json<custom_table_saved_views::Model>, AppError> {
    Ok(Json(state.custom_table_saved_view_service.create(table_uuid, payload.view_type, payload.name, payload.config).await?))
}
pub async fn update_saved_view(State(state): State<AppState>, Path((table_uuid, uuid)): Path<(Uuid, Uuid)>, Json(payload): Json<UpdateSavedViewRequest>) -> Result<Json<custom_table_saved_views::Model>, AppError> {
    Ok(Json(state.custom_table_saved_view_service.update(table_uuid, uuid, payload.view_type, payload.name, payload.config).await?))
}
pub async fn delete_saved_view(State(state): State<AppState>, Path((table_uuid, uuid)): Path<(Uuid, Uuid)>) -> Result<(), AppError> {
    state.custom_table_saved_view_service.delete(table_uuid, uuid).await
}
