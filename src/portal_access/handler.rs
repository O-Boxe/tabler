use axum::{extract::{Path, State}, Json};
use uuid::Uuid;

use crate::{error::AppError, state::AppState};

use super::dto::{PortalAccessResponse, SavePortalAccessRequest};

pub async fn get_portal_accesses(
    State(state): State<AppState>,
) -> Result<Json<Vec<PortalAccessResponse>>, AppError> {
    Ok(Json(state.portal_access_service.get_portal_accesses().await?))
}
pub async fn get_portal_access(
    State(state): State<AppState>,
    Path(table_uuid): Path<Uuid>,
) -> Result<Json<Option<PortalAccessResponse>>, AppError> {
    Ok(Json(state.portal_access_service.get_portal_access(table_uuid).await?))
}

pub async fn create_portal_access(
    State(state): State<AppState>,
    Json(payload): Json<SavePortalAccessRequest>,
) -> Result<Json<PortalAccessResponse>, AppError> {
    Ok(Json(state.portal_access_service.create_portal_access(payload).await?))
}

pub async fn update_portal_access(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
    Json(payload): Json<SavePortalAccessRequest>,
) -> Result<Json<PortalAccessResponse>, AppError> {
    Ok(Json(state.portal_access_service.update_portal_access(uuid, payload).await?))
}

pub async fn delete_portal_access(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
) -> Result<(), AppError> {
    state.portal_access_service.delete_portal_access(uuid).await?;
    Ok(())
}
