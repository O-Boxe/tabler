use axum::{extract::{Path, State}, Json};
use axum_extra::extract::cookie::CookieJar;
use uuid::Uuid;

use crate::{auth::cookies::portal_context, error::AppError, portal_auth::dto::CreatePortalPasswordRequest, state::AppState};

pub async fn invite_record(
    State(state): State<AppState>,
    Path((portal_access_uuid, record_id)): Path<(Uuid, i64)>,
) -> Result<Json<crate::portal_auth::dto::PortalInvitationResponse>, AppError> {
    Ok(Json(state.portal_auth_service.invite_record(portal_access_uuid, record_id).await?))
}

pub async fn create_password(
    State(state): State<AppState>,
    jar: CookieJar,
    Json(payload): Json<CreatePortalPasswordRequest>,
) -> Result<(), AppError> {
    let slug = portal_context(&jar).ok_or_else(|| AppError::Validation("portal_context is required".to_string()))?;
    let portal_access = state.portal_access_service.get_portal_access_by_slug(&slug).await?
        .ok_or(AppError::InvalidToken)?;
    state.portal_auth_service.create_password(
        portal_access.uuid, &payload.identifier, &payload.creation_code, &payload.password,
    ).await
}
