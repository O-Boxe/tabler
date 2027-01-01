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
    pub code: String,
    pub state: String,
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
    Ok(Json(state.mail_oauth_service.complete(&query.code, &query.state, &context).await?))
}
