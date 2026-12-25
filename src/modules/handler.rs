use axum::{extract::{Path, Query, State}, Json};
use chrono::DateTime;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use crate::{error::AppError, modules::{dto::ModuleDefinitionDto, import::{ModuleImportPreview, ModuleImportTestResult}}, state::AppState};

pub async fn preview_module_import(
    State(state): State<AppState>,
    Json(definition): Json<ModuleDefinitionDto>,
) -> Result<Json<ModuleImportPreview>, AppError> {
    let preview = state.module_import_service.preview_import(&definition).await?;
    Ok(Json(preview))
}

pub async fn test_module_import(
    State(state): State<AppState>,
    Json(definition): Json<ModuleDefinitionDto>,
) -> Result<Json<ModuleImportTestResult>, AppError> {
    let result = state.module_import_service.test_import(&definition).await?;
    Ok(Json(result))
}


pub async fn execute_module_import(
    State(state): State<AppState>,
    Json(definition): Json<ModuleDefinitionDto>,
) -> Result<Json<ModuleImportTestResult>, AppError> {
    let result = state.module_import_service.execute_import(&definition).await?;
    Ok(Json(result))
}

#[derive(Debug, Deserialize)]
pub struct ListModuleImportsQuery {
    pub module_uuid: Option<Uuid>,
}

#[derive(Debug, Serialize)]
pub struct ModuleImportSummary {
    pub uuid: Uuid,
    pub module_uuid: Uuid,
    pub created_at: chrono::DateTime<chrono::FixedOffset>,
}

#[derive(Debug, Serialize)]
pub struct ModuleImportDetail {
    pub uuid: Uuid,
    pub module_uuid: Uuid,
    pub created_at: chrono::DateTime<chrono::FixedOffset>,
    pub result: serde_json::Value,
}

pub async fn get_module_imports(
    State(state): State<AppState>,
    Query(query): Query<ListModuleImportsQuery>,
) -> Result<Json<Vec<ModuleImportSummary>>, AppError> {
    let imports = state.module_import_service.find_imports(query.module_uuid).await?;
    Ok(Json(imports.into_iter().map(|import| ModuleImportSummary {
        uuid: import.uuid,
        module_uuid: import.module_uuid,
        created_at: import.created_at,
    }).collect()))
}

pub async fn get_module_import(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
) -> Result<Json<ModuleImportDetail>, AppError> {
    let import = state.module_import_service.find_import(uuid).await?
        .ok_or(AppError::ModuleImportNotFound)?;

    Ok(Json(ModuleImportDetail {
        uuid: import.uuid,
        module_uuid: import.module_uuid,
        created_at: import.created_at,
        result: import.result.0,
    }))
}
