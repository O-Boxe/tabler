use axum::{
    extract::{Path, Query, State},
    Extension, Json,
};

use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, ModelTrait, QueryFilter, Set};
use uuid::Uuid;

use crate::{
    context::RequestContext, entities::roles, error::AppError, roles::dto::RoleQuery,
    state::AppState,
};

use super::{
    dto::{CreateRoleRequest, Pagination, RoleResponse, UpdateRoleRequest},
    validation::validate_role,
};
pub async fn get_roles(
    State(state): State<AppState>,
    Query(query): Query<RoleQuery>,
) -> Result<Json<Vec<RoleResponse>>, AppError> {

    if query.include.as_deref() == Some("table_roles") {
        let roles: Vec<RoleResponse> = state.role_service.get_roles_with_table_role().await?;
        return Ok(Json(roles));
    }

    let roles = state.role_service.get_roles().await?;
    Ok(Json(roles))
}

pub async fn get_role(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
) -> Result<Json<RoleResponse>, AppError> {
    let role = state.role_service.get_role(uuid).await?;

    Ok(Json(role))
}

pub async fn create_role(
    State(state): State<AppState>,
    Json(payload): Json<CreateRoleRequest>,
) -> Result<Json<RoleResponse>, AppError> {
    let role = state.role_service.create_role(payload).await?;

    Ok(Json(role))
}

pub async fn update_role(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
    Json(payload): Json<UpdateRoleRequest>,
) -> Result<Json<RoleResponse>, AppError> {
    let role = state.role_service.update_role(uuid, payload).await?;

    Ok(Json(role))
}

pub async fn delete_role(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
    Extension(context): Extension<RequestContext>,
) -> Result<(), AppError> {
    state.role_service.delete_role(uuid).await?;

    Ok(())
}
