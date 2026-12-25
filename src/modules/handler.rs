use axum::{extract::State, Json};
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
