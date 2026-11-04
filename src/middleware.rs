use std::{net::SocketAddr, time::Instant};

use axum::{
    body::Body,
    extract::{ConnectInfo, State},
    http::Request,
    middleware::Next,
    response::Response,
};

use crate::{client::ClientInfo, context::RequestContext, error::AppError, state::AppState};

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

pub async fn session(
    
    State(state): State<AppState>,
    mut request: Request<Body>,
    next: Next,
) -> Result<Response, AppError> {
    let Some(header) = request.headers().get("authorization") else {
        return Ok(next.run(request).await);
    };
    let Ok(header) = header.to_str() else {
        return Ok(next.run(request).await);
    };
    let Some(access_token) = header.strip_prefix("Bearer ") else {
        return Ok(next.run(request).await);
    };
    let authenticated = state.auth.get_session(access_token).await?;
    let context = request
        .extensions_mut()
        .get_mut::<RequestContext>()
        .ok_or(AppError::InvalidToken)?;
    context.authenticate(authenticated);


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
