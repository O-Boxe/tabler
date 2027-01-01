//! Extensible integrations exposed by the API.
//!
//! Each integration owns its routes and implementation in its own directory.
//! The shared AppState is injected by Axum, giving handlers access to the
//! existing business services (custom tables, fields, constants, dashboards, ...).

pub mod google_gemini;

use axum::Router;
use crate::state::AppState;

/// Collects all integration routers. Add new integration modules here.
pub fn routes() -> Router<AppState> {
    Router::new().merge(google_gemini::routes())
}
