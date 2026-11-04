use axum::{
    Extension, Json, extract::{Path, Query, State},
};

use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, ModelTrait, QueryFilter, Set,
};

use crate::{
    context::RequestContext, entities::{{entity}}s, error::AppError, state::AppState,
};

use super::{
    dto::{
        Create{{Entity}}Request,
        Pagination,
        Update{{Entity}}Request,
        {{Entity}}Response,
    },
    validation::validate_{{entity}},
};
pub async fn get_{{entity}}s(
    State(state): State<AppState>,
    Query(params): Query<Pagination>,
) -> Result<Json<Vec<{{Entity}}Response>>, AppError> {

    let {{entity}}s = state.{{entity}}s.get_{{entity}}s().await?;

    Ok(Json({{entity}}s))
}

pub async fn get_{{entity}}(
    State(state): State<AppState>,
    Path(id): Path<i32>,
) -> Result<Json<{{Entity}}Response>, AppError> {
    let {{entity}} = state.{{entity}}s.get_{{entity}}(id).await?;

    Ok(Json({{entity}}))
}

pub async fn create_{{entity}}(
    State(state): State<AppState>,
    Json(payload): Json<Create{{Entity}}Request>,
) -> Result<Json<{{Entity}}Response>, AppError> {
    let {{entity}} = state.{{entity}}s
        .create_{{entity}}(payload)
        .await?;

    Ok(Json({{entity}}))
}

pub async fn update_{{entity}}(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    Json(payload): Json<Update{{Entity}}Request>,
) -> Result<Json<{{Entity}}Response>, AppError> {
    let {{entity}} = state.{{entity}}s
        .update_{{entity}}(id, payload)
        .await?;

    Ok(Json({{entity}}))
}


pub async fn delete_{{entity}}(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    Extension(context): Extension<RequestContext>,
) -> Result<(), AppError> {
    state.{{entity}}s
        .delete_{{entity}}(id)
        .await?;

    Ok(())
}
