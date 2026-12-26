use axum::{
    extract::Extension,
    extract::Extension,
    extract::{Path, State},
    Json,
};
use uuid::Uuid;

use crate::{
    dashboard::{
        CreateRow, CreateSheet, CreateWidget, UpdateRow, UpdateSheet, UpdateWidget, WidgetDetails,
        WidgetPayload, WidgetTestResult, SearchCountResult,
    },
    entities::{
        dashboard_calculations, dashboard_rows, dashboard_searches, dashboard_sheets,
        dashboard_widgets,
    },
    context::RequestContext,
    context::RequestContext,
    error::AppError,
    state::AppState,
};

pub async fn list_sheets(
    State(s): State<AppState>,
) -> Result<Json<Vec<dashboard_sheets::Model>>, AppError> {
    Ok(Json(s.dashboard_sheet_service.list().await?))
}
pub async fn get_sheet(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<dashboard_sheets::Model>, AppError> {
    Ok(Json(s.dashboard_sheet_service.get(id).await?))
}
pub async fn create_sheet(
    State(s): State<AppState>,
    Json(p): Json<CreateSheet>,
) -> Result<Json<dashboard_sheets::Model>, AppError> {
    Ok(Json(s.dashboard_sheet_service.create(p).await?))
}
pub async fn update_sheet(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(p): Json<UpdateSheet>,
) -> Result<Json<dashboard_sheets::Model>, AppError> {
    Ok(Json(s.dashboard_sheet_service.update(id, p).await?))
}
pub async fn delete_sheet(State(s): State<AppState>, Path(id): Path<Uuid>) -> Result<(), AppError> {
    s.dashboard_sheet_service.delete(id).await
}

pub async fn list_rows(
    State(s): State<AppState>,
    Path(sheet_id): Path<Uuid>,
) -> Result<Json<Vec<dashboard_rows::Model>>, AppError> {
    Ok(Json(s.dashboard_row_service.list(sheet_id).await?))
}
pub async fn create_row(
    State(s): State<AppState>,
    Path(sheet_id): Path<Uuid>,
    Json(p): Json<CreateRow>,
) -> Result<Json<dashboard_rows::Model>, AppError> {
    Ok(Json(s.dashboard_row_service.create(sheet_id, p).await?))
}
pub async fn update_row(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(p): Json<UpdateRow>,
) -> Result<Json<dashboard_rows::Model>, AppError> {
    Ok(Json(s.dashboard_row_service.update(id, p).await?))
}
pub async fn delete_row(State(s): State<AppState>, Path(id): Path<Uuid>) -> Result<(), AppError> {
    s.dashboard_row_service.delete(id).await
}

pub async fn list_widgets(
    State(s): State<AppState>,
    Path(row_id): Path<Uuid>,
) -> Result<Json<Vec<dashboard_widgets::Model>>, AppError> {
    Ok(Json(s.dashboard_widget_service.list(row_id).await?))
}
pub async fn create_widget(
    State(s): State<AppState>,
    Path(row_id): Path<Uuid>,
    Json(p): Json<WidgetPayload>,
) -> Result<Json<WidgetDetails>, AppError> {
    Ok(Json(
        s.dashboard_widget_service.create_full(row_id, p).await?,
    ))
}
pub async fn get_widget(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<WidgetDetails>, AppError> {
    Ok(Json(s.dashboard_widget_service.get(id).await?))
}
pub async fn count_dashboard_search(
    State(s): State<AppState>,
    Path(search_id): Path<Uuid>,
    Extension(context): Extension<RequestContext>,
) -> Result<Json<SearchCountResult>, AppError> {
    Ok(Json(s.dashboard_widget_service.count_search(search_id, context).await?))
}

pub async fn test_widget(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Extension(context): Extension<RequestContext>,
) -> Result<Json<WidgetTestResult>, AppError> {
    Ok(Json(s.dashboard_widget_service.test(id, context).await?))
}

pub async fn update_widget(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(p): Json<WidgetPayload>,
) -> Result<Json<WidgetDetails>, AppError> {
    Ok(Json(s.dashboard_widget_service.update_full(id, p).await?))
}
pub async fn move_widget(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(p): Json<crate::dashboard::MoveWidget>,
) -> Result<(), AppError> {
    s.dashboard_widget_service.move_to_row(id, p).await
}

pub async fn delete_widget(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<(), AppError> {
    s.dashboard_widget_service.delete(id).await
}
