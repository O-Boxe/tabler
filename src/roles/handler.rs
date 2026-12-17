use axum::{
    Extension, Json, extract::{Path, Query, State},
};

use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, ModelTrait, QueryFilter, Set,
};
use uuid::Uuid;

use crate::{
    context::RequestContext, entities::roles, error::AppError, state::AppState,
};

use super::{
    dto::{
        CreateRoleRequest,
        Pagination,
        UpdateRoleRequest,
        RoleResponse,
    },
    validation::validate_role,
};
pub async fn get_roles(
    State(state): State<AppState>
) -> Result<Json<Vec<RoleResponse>>, AppError> {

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
    let role = state.role_service
        .create_role(payload)
        .await?;

    Ok(Json(role))
}

pub async fn update_role(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
    Json(payload): Json<UpdateRoleRequest>,
) -> Result<Json<RoleResponse>, AppError> {
    let role = state.role_service
        .update_role(uuid, payload)
        .await?;

    Ok(Json(role))
}


pub async fn delete_role(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
    Extension(context): Extension<RequestContext>,
) -> Result<(), AppError> {
    state.role_service
        .delete_role(uuid)
        .await?;

    Ok(())
}
