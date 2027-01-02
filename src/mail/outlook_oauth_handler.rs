use axum::{extract::{Extension, Query, State}, Json};
use serde::Deserialize;
use crate::{context::RequestContext, error::AppError, state::AppState};
use super::accounts::MailAccountSummary;
use super::oauth_handler::OAuthUrlResponse;

#[derive(Debug, Deserialize)]
pub struct Callback {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
    pub error_description: Option<String>,
}

pub async fn start(State(state): State<AppState>, Extension(context): Extension<RequestContext>) -> Result<Json<OAuthUrlResponse>, AppError> {
    Ok(Json(OAuthUrlResponse { authorization_url: state.outlook_oauth_service.authorization_url(&context).await? }))
}

pub async fn complete(State(state): State<AppState>, Extension(context): Extension<RequestContext>, Query(query): Query<Callback>) -> Result<Json<MailAccountSummary>, AppError> {
    if let Some(error) = query.error {
        let detail = query.error_description.unwrap_or_default();
        return Err(AppError::Integration(format!("Microsoft OAuth authorization failed: {error} {detail}")));
    }
    let code = query.code.as_deref().ok_or_else(|| AppError::Validation("Microsoft OAuth callback is missing the authorization code.".into()))?;
    let oauth_state = query.state.as_deref().ok_or_else(|| AppError::Validation("Microsoft OAuth callback is missing the state.".into()))?;
    Ok(Json(state.outlook_oauth_service.complete(code, oauth_state, &context).await?))
}
