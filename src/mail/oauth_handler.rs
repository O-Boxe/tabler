use axum::{extract::{Extension, Query, State}, Json};
use serde::{Deserialize, Serialize};

use crate::{context::RequestContext, error::AppError, state::AppState};
use super::accounts::MailAccountSummary;

#[derive(Debug, Serialize)]
pub struct OAuthUrlResponse {
    pub authorization_url: String,
}

#[derive(Debug, Deserialize)]
pub struct GoogleOAuthCallback {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

pub async fn start_google(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
) -> Result<Json<OAuthUrlResponse>, AppError> {
    Ok(Json(OAuthUrlResponse {
        authorization_url: state.mail_oauth_service.authorization_url(&context).await?,
    }))
}

pub async fn complete_google(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Query(query): Query<GoogleOAuthCallback>,
) -> Result<Json<MailAccountSummary>, AppError> {
    if let Some(error) = query.error {
        return Err(AppError::Integration(format!("Google OAuth authorization failed: {error}")));
    }
    let code = query.code.as_deref()
        .ok_or_else(|| AppError::Validation("Google OAuth callback is missing the authorization code.".into()))?;
    let oauth_state = query.state.as_deref()
        .ok_or_else(|| AppError::Validation("Google OAuth callback is missing the state.".into()))?;
    Ok(Json(state.mail_oauth_service.complete(code, oauth_state, &context).await?))
}
