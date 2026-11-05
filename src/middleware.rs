use std::net::SocketAddr;

use axum::{
    body::Body,
    extract::{ConnectInfo, State},
    http::{Request, header::AUTHORIZATION},
    middleware::Next,
    response::Response,
};
use axum_extra::extract::cookie::CookieJar;

use crate::{
    auth::handler::ACCESS_COOKIE, client::ClientInfo, context::RequestContext, error::AppError,
    state::AppState,
};

pub async fn request_context(mut request: Request<Body>, next: Next) -> Response {
    let user_agent = request
        .headers()
        .get("user-agent")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);

    let ip = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|info| info.0.ip().to_string())
        .unwrap_or_else(|| "unknown".to_string());

    let client = ClientInfo::from_user_agent(user_agent.as_deref());

    let context = RequestContext::new(
        ip,
        user_agent,
        client.os,
        client.browser,
        client.device,
        client.device_type,
    );

    request.extensions_mut().insert(context);

    next.run(request).await
}

/// Cherche l'access token : d'abord dans le cookie HttpOnly (navigateur),
/// puis dans `Authorization: Bearer` (curl, clients non-navigateur).
/// Supprime le repli sur le header si tu veux n'accepter que les cookies.
fn extract_access_token(request: &Request<Body>) -> Option<String> {
    let jar = CookieJar::from_headers(request.headers());

    if let Some(cookie) = jar.get(ACCESS_COOKIE) {
        return Some(cookie.value().to_owned());
    }

    request
        .headers()
        .get(AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::to_owned)
}

pub async fn session(
    State(state): State<AppState>,
    mut request: Request<Body>,
    next: Next,
) -> Result<Response, AppError> {
    let Some(access_token) = extract_access_token(&request) else {
        return Ok(next.run(request).await);
    };

    match state.auth.get_session(&access_token).await {
        Ok(authenticated) => {
            let context = request
                .extensions_mut()
                .get_mut::<RequestContext>()
                .ok_or(AppError::InvalidToken)?;

            context.authenticate(authenticated);
        }
        // Le cookie est envoyé automatiquement par le navigateur, même s'il est expiré
        // ou révoqué. On ne bloque donc pas ici : la requête reste non authentifiée.
        // Les routes publiques (login, refresh) passent, et `require_auth` refuse le reste.
        Err(AppError::InvalidToken) => {
            // tracing::debug!("access token invalide ou expiré, requête non authentifiée");
        }
        // Les autres erreurs (base de données, etc.) remontent normalement.
        Err(err) => return Err(err),
    }

    Ok(next.run(request).await)
}

pub async fn require_auth(request: Request<Body>, next: Next) -> Result<Response, AppError> {
    let context = request
        .extensions()
        .get::<RequestContext>()
        .ok_or(AppError::InvalidToken)?;

    if !context.is_authenticated() {
        return Err(AppError::AccessRestricted);
    }

    Ok(next.run(request).await)
}