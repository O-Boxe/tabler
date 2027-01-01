use axum::{extract::State, Json};
use serde::Serialize;

use crate::state::AppState;

#[derive(Serialize)]
pub struct IntegrationStatus {
    integration: &'static str,
    available: bool,
    tables_count: usize,
    constants_count: usize,
}

/// Small integration endpoint demonstrating access to shared Tabler services.
/// Integration handlers can call custom_table_service, constant_service,
/// custom_table_record_service, etc. from AppState in exactly the same way.
pub async fn status(State(state): State<AppState>) -> Result<Json<IntegrationStatus>, crate::error::AppError> {
    let tables = state.custom_table_service.list_tables().await?;
    let constants = state.constant_service.list_constants().await?;

    Ok(Json(IntegrationStatus {
        integration: "google-gemini",
        available: true,
        tables_count: tables.len(),
        constants_count: constants.len(),
    }))
}
