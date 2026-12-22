use axum::{extract::{Path, State}, Json};
use uuid::Uuid;

use crate::{
    dashboard::{CreateCalculation, CreateRow, CreateSearch, CreateSheet, CreateWidget, UpdateCalculation, UpdateRow, UpdateSearch, UpdateSheet, UpdateWidget},
    entities::{dashboard_calculations, dashboard_rows, dashboard_searches, dashboard_sheets, dashboard_widgets},
    error::AppError,
    state::AppState,
};

pub async fn list_sheets(State(s): State<AppState>) -> Result<Json<Vec<dashboard_sheets::Model>>, AppError> { Ok(Json(s.dashboard_sheet_service.list().await?)) }
pub async fn get_sheet(State(s): State<AppState>, Path(id): Path<Uuid>) -> Result<Json<dashboard_sheets::Model>, AppError> { Ok(Json(s.dashboard_sheet_service.get(id).await?)) }
pub async fn create_sheet(State(s): State<AppState>, Json(p): Json<CreateSheet>) -> Result<Json<dashboard_sheets::Model>, AppError> { Ok(Json(s.dashboard_sheet_service.create(p).await?)) }
pub async fn update_sheet(State(s): State<AppState>, Path(id): Path<Uuid>, Json(p): Json<UpdateSheet>) -> Result<Json<dashboard_sheets::Model>, AppError> { Ok(Json(s.dashboard_sheet_service.update(id,p).await?)) }
pub async fn delete_sheet(State(s): State<AppState>, Path(id): Path<Uuid>) -> Result<(), AppError> { s.dashboard_sheet_service.delete(id).await }

pub async fn list_rows(State(s): State<AppState>, Path(sheet_id): Path<Uuid>) -> Result<Json<Vec<dashboard_rows::Model>>, AppError> { Ok(Json(s.dashboard_row_service.list(sheet_id).await?)) }
pub async fn create_row(State(s): State<AppState>, Path(sheet_id): Path<Uuid>, Json(p): Json<CreateRow>) -> Result<Json<dashboard_rows::Model>, AppError> { Ok(Json(s.dashboard_row_service.create(sheet_id,p).await?)) }
pub async fn update_row(State(s): State<AppState>, Path(id): Path<Uuid>, Json(p): Json<UpdateRow>) -> Result<Json<dashboard_rows::Model>, AppError> { Ok(Json(s.dashboard_row_service.update(id,p).await?)) }
pub async fn delete_row(State(s): State<AppState>, Path(id): Path<Uuid>) -> Result<(), AppError> { s.dashboard_row_service.delete(id).await }

pub async fn list_widgets(State(s): State<AppState>, Path(row_id): Path<Uuid>) -> Result<Json<Vec<dashboard_widgets::Model>>, AppError> { Ok(Json(s.dashboard_widget_service.list(row_id).await?)) }
pub async fn create_widget(State(s): State<AppState>, Path(row_id): Path<Uuid>, Json(p): Json<CreateWidget>) -> Result<Json<dashboard_widgets::Model>, AppError> { Ok(Json(s.dashboard_widget_service.create(row_id,p).await?)) }
pub async fn update_widget(State(s): State<AppState>, Path(id): Path<Uuid>, Json(p): Json<UpdateWidget>) -> Result<Json<dashboard_widgets::Model>, AppError> { Ok(Json(s.dashboard_widget_service.update(id,p).await?)) }
pub async fn delete_widget(State(s): State<AppState>, Path(id): Path<Uuid>) -> Result<(), AppError> { s.dashboard_widget_service.delete(id).await }

pub async fn list_searches(State(s): State<AppState>, Path(widget_id): Path<Uuid>) -> Result<Json<Vec<dashboard_searches::Model>>, AppError> { Ok(Json(s.dashboard_widget_service.searches(widget_id).await?)) }
pub async fn create_search(State(s): State<AppState>, Path(widget_id): Path<Uuid>, Json(p): Json<CreateSearch>) -> Result<Json<dashboard_searches::Model>, AppError> { Ok(Json(s.dashboard_widget_service.create_search(widget_id,p).await?)) }
pub async fn update_search(State(s): State<AppState>, Path((widget_id,id)): Path<(Uuid,Uuid)>, Json(p): Json<UpdateSearch>) -> Result<Json<dashboard_searches::Model>, AppError> { Ok(Json(s.dashboard_widget_service.update_search(widget_id,id,p).await?)) }
pub async fn delete_search(State(s): State<AppState>, Path((widget_id,id)): Path<(Uuid,Uuid)>) -> Result<(), AppError> { s.dashboard_widget_service.delete_search(widget_id,id).await }

pub async fn list_calculations(State(s): State<AppState>, Path(widget_id): Path<Uuid>) -> Result<Json<Vec<dashboard_calculations::Model>>, AppError> { Ok(Json(s.dashboard_widget_service.calculations(widget_id).await?)) }
pub async fn create_calculation(State(s): State<AppState>, Path(widget_id): Path<Uuid>, Json(p): Json<CreateCalculation>) -> Result<Json<dashboard_calculations::Model>, AppError> { Ok(Json(s.dashboard_widget_service.create_calculation(widget_id,p).await?)) }
pub async fn update_calculation(State(s): State<AppState>, Path((widget_id,id)): Path<(Uuid,Uuid)>, Json(p): Json<UpdateCalculation>) -> Result<Json<dashboard_calculations::Model>, AppError> { Ok(Json(s.dashboard_widget_service.update_calculation(widget_id,id,p).await?)) }
pub async fn delete_calculation(State(s): State<AppState>, Path((widget_id,id)): Path<(Uuid,Uuid)>) -> Result<(), AppError> { s.dashboard_widget_service.delete_calculation(widget_id,id).await }
