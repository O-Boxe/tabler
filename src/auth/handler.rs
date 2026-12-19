use axum::{
    Extension, Json,
    extract::State,
    http::StatusCode,
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use time::Duration;

use crate::{
    auth::{
        cookies::{
            portal_context, read_portal_users, remove_portal_user, upsert_portal_user,
            write_portal_users, PortalUserCookie,
        },
        dto::{LoginRequest, UserSessionResponse},
    },
    context::RequestContext,
    error::AppError,
    state::AppState,
};

// À garder alignée avec la durée de vie du refresh token.
const REFRESH_MAX_AGE: Duration = Duration::days(30);

fn cookie_secure() -> bool {
    std::env::var("COOKIE_SECURE")
        .map(|v| v != "false")
        .unwrap_or(!cfg!(debug_assertions))
}

fn build_cookie(
    name: &'static str,
    value: String,
    path: &'static str,
    max_age: Duration,
) -> Cookie<'static> {
    Cookie::build((name, value))
        .http_only(true)
        .secure(cookie_secure())
        .same_site(SameSite::Lax)
        .path(path)
        .max_age(max_age)
        .build()
}

fn clear_auth_cookies(jar: CookieJar) -> CookieJar {
    jar.remove(
        Cookie::build((crate::auth::cookies::PORTAL_USERS_COOKIE, ""))
            .path("/")
            .build(),
    )
}

fn set_portal_users_cookie(jar: CookieJar, users: &[PortalUserCookie]) -> CookieJar {
    jar.add(build_cookie(
        crate::auth::cookies::PORTAL_USERS_COOKIE,
        write_portal_users(users),
        "/",
        REFRESH_MAX_AGE,
    ))
}

async fn resolve_portal_access(
    state: &AppState,
    jar: &CookieJar,
) -> Result<Option<uuid::Uuid>, AppError> {
    let Some(slug) = portal_context(jar) else {
        return Ok(None);
    };

    state
        .portal_access_service
        .get_portal_access_by_slug(&slug)
        .await?
        .map(|portal_access| Some(portal_access.uuid))
        .ok_or_else(|| AppError::Validation(format!("portal context '{}' is not configured", slug)))
}

pub async fn login(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    jar: CookieJar,
    Json(payload): Json<LoginRequest>,
) -> Result<(CookieJar, StatusCode), AppError> {
    let portal_access = resolve_portal_access(&state, &jar).await?;
    let tokens = match portal_access {
        Some(_portal_access_uuid) => state.portal_auth_service.login(payload, context).await?,
        None => state.auth.login(payload, context).await?,
    };

    let mut users = read_portal_users(&jar);
    upsert_portal_user(&mut users, PortalUserCookie {
        portal_access,
        access_token: tokens.access_token.clone(),
        refresh_token: tokens.refresh_token.clone(),
    });

    Ok((
        set_portal_users_cookie(jar, &users),
        StatusCode::NO_CONTENT,
    ))
}


pub async fn refresh(
    State(state): State<AppState>,
    jar: CookieJar,
) -> Result<(CookieJar, StatusCode), AppError> {
    let portal_access = resolve_portal_access(&state, &jar).await?;
    let mut users = read_portal_users(&jar);
    let selected = users
        .iter()
        .position(|entry| entry.portal_access == portal_access);
    let refresh_token = selected
        .and_then(|index| users.get(index).map(|entry| entry.refresh_token.clone()))
        .ok_or(AppError::InvalidToken)?;

    let tokens = match portal_access {
        Some(portal_access_uuid) => state.portal_auth_service.refresh(&refresh_token, portal_access_uuid).await?,
        None => state.auth.refresh(&refresh_token, None).await?,
    };
    upsert_portal_user(&mut users, PortalUserCookie {
        portal_access,
        access_token: tokens.access_token.clone(),
        refresh_token: tokens.refresh_token.clone(),
    });

    Ok((
        set_portal_users_cookie(jar, &users),
        StatusCode::NO_CONTENT,
    ))
}

pub async fn logout(
    State(state): State<AppState>,
    jar: CookieJar,
) -> Result<(CookieJar, StatusCode), AppError> {
    let portal_access = resolve_portal_access(&state, &jar).await?;
    let mut users = read_portal_users(&jar);
    let refresh_token = users
        .iter()
        .find(|entry| entry.portal_access == portal_access)
        .map(|entry| entry.refresh_token.clone());

    if let Some(refresh_token) = refresh_token {
        // On ignore l'erreur : même si la révocation échoue, on supprime les cookies.
        let _ = match portal_access {
            Some(portal_access_uuid) => state.portal_auth_service.logout(&refresh_token, portal_access_uuid).await,
            None => state.auth.logout(&refresh_token, None).await,
        };
    }

    remove_portal_user(&mut users, portal_access);
    Ok((
        set_portal_users_cookie(clear_auth_cookies(jar), &users),
        StatusCode::NO_CONTENT,
    ))
}

pub async fn get_session(
    Extension(context): Extension<RequestContext>,
) -> Result<Json<UserSessionResponse>, AppError> {
    let session = context.user_session.ok_or(AppError::InvalidToken)?;

    Ok(Json(session))
}
