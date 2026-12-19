use axum_extra::extract::cookie::CookieJar;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const PORTAL_CONTEXT_COOKIE: &str = "portal_context";
pub const PORTAL_USERS_COOKIE: &str = "portal_users";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct PortalUserCookie {
    /// `None` identifies the admin portal; `Some` identifies a portal_access.
    pub portal_access: Option<Uuid>,
    pub access_token: String,
    pub refresh_token: String,
}

pub fn portal_context(jar: &CookieJar) -> Option<String> {
    jar.get(PORTAL_CONTEXT_COOKIE)
        .map(|cookie| cookie.value().trim().to_owned())
        .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("null"))
}

/// The JSON is hex encoded so the cookie value only contains cookie-safe characters.
pub fn read_portal_users(jar: &CookieJar) -> Vec<PortalUserCookie> {
    let Some(cookie) = jar.get(PORTAL_USERS_COOKIE) else {
        return Vec::new();
    };

    let Ok(bytes) = hex::decode(cookie.value()) else {
        return Vec::new();
    };

    serde_json::from_slice(&bytes).unwrap_or_default()
}

pub fn write_portal_users(users: &[PortalUserCookie]) -> String {
    let json = serde_json::to_vec(users).expect("portal user cookie must be serializable");
    hex::encode(json)
}

pub fn upsert_portal_user(users: &mut Vec<PortalUserCookie>, value: PortalUserCookie) {
    users.retain(|entry| entry.portal_access != value.portal_access);
    users.push(value);
}

pub fn remove_portal_user(users: &mut Vec<PortalUserCookie>, portal_access: Option<Uuid>) {
    users.retain(|entry| entry.portal_access != portal_access);
}
