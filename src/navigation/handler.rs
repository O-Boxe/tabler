use axum::{extract::{Path, State}, Json};
use uuid::Uuid;

use crate::{error::AppError, state::AppState};

use super::dto::{
    CreateNavigationGroupRequest, MoveNavigationItemRequest,
    NavigationGroupCustomTableResponse, NavigationGroupDashboardSheetResponse,
    NavigationGroupResponse, UpdateNavigationGroupRequest,
};

pub async fn list_navigation_groups(
    State(state): State<AppState>,
) -> Result<Json<Vec<NavigationGroupResponse>>, AppError> {
    Ok(Json(state.navigation_service.list_groups().await?))
}

pub async fn create_navigation_group(
    State(state): State<AppState>,
    Json(payload): Json<CreateNavigationGroupRequest>,
) -> Result<Json<NavigationGroupResponse>, AppError> {
    Ok(Json(state.navigation_service.create_group(payload).await?))
}

pub async fn update_navigation_group(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
    Json(payload): Json<UpdateNavigationGroupRequest>,
) -> Result<Json<NavigationGroupResponse>, AppError> {
    Ok(Json(state.navigation_service.update_group(uuid, payload).await?))
}

pub async fn delete_navigation_group(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
) -> Result<(), AppError> {
    state.navigation_service.delete_group(uuid).await?;
    Ok(())
}

pub async fn list_hidden_custom_tables(
    State(state): State<AppState>,
) -> Result<Json<Vec<Uuid>>, AppError> {
    Ok(Json(state.navigation_service.list_hidden_tables().await?))
}

pub async fn hide_custom_table(
    State(state): State<AppState>,
    Path(table_uuid): Path<Uuid>,
) -> Result<(), AppError> {
    state.navigation_service.hide_table(table_uuid).await?;
    Ok(())
}

pub async fn show_custom_table(
    State(state): State<AppState>,
    Path(table_uuid): Path<Uuid>,
) -> Result<(), AppError> {
    state.navigation_service.show_table(table_uuid).await?;
    Ok(())
}

pub async fn list_navigation_group_tables(
    State(state): State<AppState>,
    Path(group_uuid): Path<Uuid>,
) -> Result<Json<Vec<NavigationGroupCustomTableResponse>>, AppError> {
    Ok(Json(state.navigation_service.list_group_tables(group_uuid).await?))
}

pub async fn move_custom_table_to_group(
    State(state): State<AppState>,
    Path(table_uuid): Path<Uuid>,
    Json(payload): Json<MoveNavigationItemRequest>,
) -> Result<Json<NavigationGroupCustomTableResponse>, AppError> {
    Ok(Json(state.navigation_service.move_table(table_uuid, payload.group_uuid, payload.position).await?))
}

pub async fn unlink_custom_table_from_group(
    State(state): State<AppState>,
    Path((group_uuid, table_uuid)): Path<(Uuid, Uuid)>,
) -> Result<(), AppError> {
    state.navigation_service.unlink_table(table_uuid, group_uuid).await?;
    Ok(())
}

pub async fn list_navigation_group_sheets(
    State(state): State<AppState>,
    Path(group_uuid): Path<Uuid>,
) -> Result<Json<Vec<NavigationGroupDashboardSheetResponse>>, AppError> {
    Ok(Json(state.navigation_service.list_group_sheets(group_uuid).await?))
}

pub async fn move_dashboard_sheet_to_group(
    State(state): State<AppState>,
    Path(sheet_uuid): Path<Uuid>,
    Json(payload): Json<MoveNavigationItemRequest>,
) -> Result<Json<NavigationGroupDashboardSheetResponse>, AppError> {
    Ok(Json(state.navigation_service.move_sheet(sheet_uuid, payload.group_uuid, payload.position).await?))
}

pub async fn unlink_dashboard_sheet_from_group(
    State(state): State<AppState>,
    Path((group_uuid, sheet_uuid)): Path<(Uuid, Uuid)>,
) -> Result<(), AppError> {
    state.navigation_service.unlink_sheet(sheet_uuid, group_uuid).await?;
    Ok(())
}
