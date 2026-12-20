use crate::{error::AppError, state::AppState};
use axum::{
    extract::{Path, State},
    Json,
};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct GroupInput {
    pub name: String,
    pub normalized_name: String,
    pub slug: String,
}
#[derive(Deserialize)]
pub struct ConstantInput {
    pub name: String,
    pub normalized_name: String,
    pub field_type: String,
    pub props: Value,
    pub group_uuid: Option<Uuid>,
}
pub async fn get_groups(
    State(s): State<AppState>,
) -> Result<Json<Vec<crate::entities::constant_groups::Model>>, AppError> {
    Ok(Json(s.constant_service.list_groups().await?))
}
pub async fn delete_group(
    State(s): State<AppState>,
    Path(uuid): Path<Uuid>,
) -> Result<(), AppError> {
    s.constant_service.delete_group(uuid).await?;
    Ok(())
}
pub async fn get_constants(
    State(s): State<AppState>,
) -> Result<Json<Vec<crate::entities::constants::Model>>, AppError> {
    Ok(Json(s.constant_service.list_constants().await?))
}
pub async fn create_group(
    State(s): State<AppState>,
    Json(p): Json<GroupInput>,
) -> Result<Json<crate::entities::constant_groups::Model>, AppError> {
    Ok(Json(
        s.constant_service
            .create_group(p.name, p.normalized_name, p.slug)
            .await?,
    ))
}
pub async fn create_constant(
    State(s): State<AppState>,
    Json(p): Json<ConstantInput>,
) -> Result<Json<crate::entities::constants::Model>, AppError> {
    Ok(Json(
        s.constant_service
            .create(
                p.name,
                p.normalized_name,
                p.field_type,
                p.props,
                p.group_uuid,
            )
            .await?,
    ))
}
pub async fn update_props(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(props): Json<Value>,
) -> Result<Json<crate::entities::constants::Model>, AppError> {
    Ok(Json(s.constant_service.update_props(id, props).await?))
}
pub async fn delete_constant(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<(), AppError> {
    s.constant_service.delete(id).await?;
    Ok(())
}
pub async fn set_values(
    State(s): State<AppState>,
    Json(values): Json<Value>,
) -> Result<(), AppError> {
    s.constant_service.set_values(values).await?;
    Ok(())
}
