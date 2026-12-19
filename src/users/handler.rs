use axum::{
    Extension, Json, extract::{Path, Query, State},
};

use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, ModelTrait, QueryFilter, Set,
};
use std::convert::TryFrom;

use crate::{
    context::RequestContext, entities::users, error::AppError, state::AppState,
};

use super::{
    dto::{
        CreateUserRequest,
        Pagination,
        UpdateUserRequest,
        UserResponse,
    },
    validation::validate_user,
};
pub async fn get_users(
    State(state): State<AppState>,
    Query(params): Query<Pagination>,
) -> Result<Json<Vec<UserResponse>>, AppError> {
    println!("page = {}", params.page);
    println!("limit = {}", params.limit);

    let users = state.user_service.get_users().await?;

    Ok(Json(users))
}

pub async fn get_user(
    State(state): State<AppState>,
    Path(id): Path<i32>,
) -> Result<Json<UserResponse>, AppError> {
    let user = state.user_service.get_user(id).await?;

    Ok(Json(user))
}

pub async fn create_user(
    State(state): State<AppState>,
    Json(payload): Json<CreateUserRequest>,
) -> Result<Json<UserResponse>, AppError> {
    let user = state.user_service
        .create_user(payload)
        .await?;

    Ok(Json(user))
}

pub async fn update_user(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    Json(payload): Json<UpdateUserRequest>,
) -> Result<Json<UserResponse>, AppError> {
    let user = state.user_service
        .update_user(id, payload)
        .await?;

    Ok(Json(user))
}


pub async fn delete_user(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
) -> Result<(), AppError> {
    state.user_service
        .delete_user(i32::try_from(context.user_session.unwrap().user.id)
            .map_err(|_| AppError::InvalidToken)?)
        .await?;

    Ok(())
}
