use axum::{extract::{Path, Query, State}, Json};
use uuid::Uuid;

use crate::{
    error::AppError,
    pdf::projection_mapping_dto::{ListPdfProjectionMappingsQuery, SavePdfProjectionMappingRequest},
    state::AppState,
};

pub async fn list_pdf_projection_mappings(
    State(state): State<AppState>,
    Query(query): Query<ListPdfProjectionMappingsQuery>,
) -> Result<Json<Vec<crate::entities::pdf_projection_mappings::Model>>, AppError> {
    Ok(Json(state.pdf_projection_mapping_service.list(query.table_uuid, query.pdf_uuid).await?))
}

pub async fn get_pdf_projection_mapping(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
) -> Result<Json<crate::entities::pdf_projection_mappings::Model>, AppError> {
    Ok(Json(state.pdf_projection_mapping_service.get(uuid).await?))
}

pub async fn create_pdf_projection_mapping(
    State(state): State<AppState>,
    Json(payload): Json<SavePdfProjectionMappingRequest>,
) -> Result<Json<crate::entities::pdf_projection_mappings::Model>, AppError> {
    Ok(Json(state.pdf_projection_mapping_service.create(
        payload.table_uuid, payload.pdf_uuid, payload.mapping,
    ).await?))
}

pub async fn update_pdf_projection_mapping(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
    Json(payload): Json<SavePdfProjectionMappingRequest>,
) -> Result<Json<crate::entities::pdf_projection_mappings::Model>, AppError> {
    Ok(Json(state.pdf_projection_mapping_service.update(
        uuid, payload.table_uuid, payload.pdf_uuid, payload.mapping,
    ).await?))
}

pub async fn delete_pdf_projection_mapping(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
) -> Result<(), AppError> {
    state.pdf_projection_mapping_service.delete(uuid).await
}
