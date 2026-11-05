use axum::{Extension, Json, extract::State, http::StatusCode};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use time::Duration;

use crate::{
    auth::dto::{LoginRequest, LoginResponse, UserSessionResponse},
    context::RequestContext,
    error::AppError,
    state::AppState,
};

pub const ACCESS_COOKIE: &str = "access_token";
pub const REFRESH_COOKIE: &str = "refresh_token";

// Le Path du refresh cookie doit correspondre au préfixe réel de tes routes d'auth
// (ici /auth/refresh et /auth/logout). Adapte-le si ton préfixe est différent (ex: /api/auth).
const REFRESH_PATH: &str = "/auth";

// À garder alignés avec les durées de vie définies dans TokenService.
const ACCESS_MAX_AGE: Duration = Duration::minutes(15);
const REFRESH_MAX_AGE: Duration = Duration::days(30);

fn cookie_secure() -> bool {
    std::env::var("COOKIE_SECURE").map(|v| v != "false").unwrap_or(true)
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

fn set_auth_cookies(jar: CookieJar, tokens: &LoginResponse) -> CookieJar {
    jar.add(build_cookie(
        ACCESS_COOKIE,
        tokens.access_token.clone(),
        "/",
        ACCESS_MAX_AGE,
    ))
    .add(build_cookie(
        REFRESH_COOKIE,
        tokens.refresh_token.clone(),
        REFRESH_PATH,
        REFRESH_MAX_AGE,
    ))
}

fn clear_auth_cookies(jar: CookieJar) -> CookieJar {
    // Pour supprimer un cookie, le Path doit être identique à celui de la création.
    jar.remove(Cookie::build((ACCESS_COOKIE, "")).path("/").build())
        .remove(Cookie::build((REFRESH_COOKIE, "")).path(REFRESH_PATH).build())
}

pub async fn login(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    jar: CookieJar,
    Json(payload): Json<LoginRequest>,
) -> Result<(CookieJar, StatusCode), AppError> {
    let tokens = state.auth.login(payload, context).await?;

    Ok((set_auth_cookies(jar, &tokens), StatusCode::NO_CONTENT))
}


pub async fn refresh(
    State(state): State<AppState>,
    jar: CookieJar,
) -> Result<(CookieJar, StatusCode), AppError> {
    let refresh_token = jar
        .get(REFRESH_COOKIE)
        .map(|c| c.value().to_owned())
        .ok_or(AppError::InvalidToken)?;

    let tokens = state.auth.refresh(&refresh_token).await?;

    Ok((set_auth_cookies(jar, &tokens), StatusCode::NO_CONTENT))
}

pub async fn logout(
    State(state): State<AppState>,
    jar: CookieJar,
) -> Result<(CookieJar, StatusCode), AppError> {
    if let Some(cookie) = jar.get(REFRESH_COOKIE) {
        // On ignore l'erreur : même si la révocation échoue, on supprime les cookies.
        let _ = state.auth.logout(cookie.value()).await;
    }

    Ok((clear_auth_cookies(jar), StatusCode::NO_CONTENT))
}

pub async fn get_session(
    Extension(context): Extension<RequestContext>,
) -> Result<Json<UserSessionResponse>, AppError> {
    let session = context.user_session.ok_or(AppError::InvalidToken)?;

    Ok(Json(session))
}