//! Google Gemini integration: encrypted credentials, model discovery and generation.

pub mod handler;
pub mod service;

use axum::{routing::{get, post}, Router};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/integrations/google-gemini", get(handler::get_config).put(handler::save_api_key))
        // Backward-compatible path used by the initial Tabler frontend.
        .route("/integrations/gemini-api", get(handler::get_config).put(handler::save_api_key).delete(handler::delete_api_key))
        .route("/integrations/google-gemini/save-api-key", post(handler::save_api_key))
        .route("/integrations/google-gemini/models", get(handler::list_models))
        .route("/integrations/google-gemini/test", post(handler::test_connection))
        .route("/integrations/gemini-api/test", post(handler::test_connection))
        .route("/integrations/gemini-api/models", get(handler::list_models))
        .route("/integrations/gemini-api/generate", post(handler::generate_content))
        .route("/integrations/gemini-api/api-key", axum::routing::delete(handler::delete_api_key))
        .route("/integrations/google-gemini/generate", post(handler::generate_content))
        .route("/integrations/google-gemini/api-key", axum::routing::delete(handler::delete_api_key))
}
