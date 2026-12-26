use std::net::SocketAddr;

use axum::{
    body::Body,
    extract::{ConnectInfo, State},
    http::Request,
    middleware::Next,
    response::Response,
};
use axum_extra::extract::cookie::CookieJar;
use uuid::Uuid;

use crate::{
    auth::cookies::{portal_context, read_portal_users},
    client::ClientInfo,
    context::RequestContext,
    error::AppError,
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
    let jar = CookieJar::from_headers(request.headers());
    let portal_slug = portal_context(&jar);

    let context = RequestContext::new(
        ip,
        user_agent,
        client.os,
        client.browser,
        client.device,
        client.device_type,
        portal_slug,
        None,
        None,
    );

    request.extensions_mut().insert(context);

    next.run(request).await
}

async fn resolve_portal_user_role(
    state: &AppState,
    portal_table_uuid: Uuid,
    user_record_id: i64,
) -> Result<
    (
        crate::roles::dto::RoleResponse,
        crate::custom_tables::records::CustomTableRecordResponse,
    ),
    AppError,
> {
    use uuid::Uuid;

    // Récupération de la configuration du portail.
    let portal_access = state
        .portal_access_service
        .get_portal_access(portal_table_uuid)
        .await?
        .ok_or(AppError::AccessRestricted)?;

    // Récupération des champs de la table.
    let table = state
        .custom_table_service
        .get_table_with_fields(portal_table_uuid)
        .await?;

    let role_field = table
        .custom_fields
        .unwrap_or_default()
        .into_iter()
        .find(|field| field.uuid == portal_access.role_field_uuid)
        .ok_or(AppError::AccessRestricted)?;

    if role_field.field_type != "role" {
        return Err(AppError::AccessRestricted);
    }

    // Récupération de l'enregistrement du portal_user.
    let record = state
        .custom_table_record_service
        .get_record(portal_table_uuid, user_record_id.to_string())
        .await?;

    // Le champ role contient l'UUID du rôle.
    let role_uuid = record
        .values
        .get(&role_field.normalized_name)
        .and_then(serde_json::Value::as_str)
        .and_then(|value| Uuid::parse_str(value).ok())
        .ok_or(AppError::AccessRestricted)?;

    // Chargement et vérification du rôle.
    let role = state
        .role_service
        .get_portal_role(role_uuid, portal_table_uuid)
        .await?;

    Ok((role, record))
}

pub async fn session(
    State(state): State<AppState>,
    mut request: Request<Body>,
    next: Next,
) -> Result<Response, AppError> {
    let jar = CookieJar::from_headers(request.headers());
    let portal_slug = portal_context(&jar);
    let portal_access = match portal_slug.as_deref() {
        Some(slug) => {
            state
                .portal_access_service
                .get_portal_access_by_slug(slug)
                .await?
        }
        None => None,
    };
    let portal_access_uuid = portal_access.as_ref().map(|value| value.uuid);
    let portal_table_uuid = portal_access.as_ref().map(|value| value.table_uuid);

    // An unknown or unconfigured portal context must never inherit admin auth.
    if portal_slug.is_some() && portal_access_uuid.is_none() {
        return Ok(next.run(request).await);
    }

    if let Some(context) = request.extensions_mut().get_mut::<RequestContext>() {
        context.portal_access_uuid = portal_access_uuid;
        context.portal_table_uuid = portal_table_uuid;
    }

    let portal_token = read_portal_users(&jar)
        .into_iter()
        .find(|entry| entry.portal_access == portal_access_uuid)
        .map(|entry| entry.access_token);

    let Some(access_token) = portal_token else {
        return Ok(next.run(request).await);
    };

    let session_result = match portal_access_uuid {
        Some(portal_access_uuid) => {
            state
                .portal_auth_service
                .get_session(&access_token, portal_access_uuid)
                .await
        }
        None => state.auth.get_session(&access_token, None).await,
    };

    match session_result {
        Ok(authenticated) => {
            let context = request
                .extensions_mut()
                .get_mut::<RequestContext>()
                .ok_or(AppError::InvalidToken)?;

            // Un portal_user doit obligatoirement avoir un rôle valide.
            if let Some(portal_table_uuid) = portal_table_uuid {
                let (role, record) =
                    resolve_portal_user_role(&state, portal_table_uuid, authenticated.user.id)
                        .await?;

                context.user_role = Some(role);
                context.portal_record = Some(record);
            }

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

    if context.portal_context.is_some() && context.portal_access_uuid.is_none() {
        return Err(AppError::AccessRestricted);
    }

    if let Some(portal_table_uuid) = context.portal_table_uuid {
        let path = request.uri().path();
        let is_session_route = matches!(path, "/auth/session" | "/auth/logout");
        let is_configured_table_route = path
            .strip_prefix("/custom-tables/")
            .and_then(|value| value.split('/').next())
            .and_then(|value| uuid::Uuid::parse_str(value).ok())
            .is_some_and(|table_uuid| table_uuid == portal_table_uuid);

        if !is_session_route && !is_configured_table_route {
            // return Err(AppError::AccessRestricted);
        }
    }

    if !context.is_authenticated() {
        return Err(AppError::AccessRestricted);
    }

    Ok(next.run(request).await)
}
