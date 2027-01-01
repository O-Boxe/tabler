//! Google Gemini integration.

mod handler;

use axum::{routing::get, Router};
use crate::state::AppState;

/// Routes owned by the Google Gemini integration.
///
/// The router is mounted below the common authenticated integration API.
pub fn routes() -> Router<AppState> {
    Router::new().route("/integrations/google-gemini/status", get(handler::status))
}
