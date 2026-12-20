use axum_extra::extract::cookie::CookieJar;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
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

/// Read the compact Base64 cookie format, with a fallback for old hex cookies.
pub fn read_portal_users(jar: &CookieJar) -> Vec<PortalUserCookie> {
    let Some(cookie) = jar.get(PORTAL_USERS_COOKIE) else {
        return Vec::new();
    };

    if let Ok(bytes) = URL_SAFE_NO_PAD.decode(cookie.value()) {
        if let Ok(users) = serde_json::from_slice(&bytes) {
            return users;
        }
    }

    hex::decode(cookie.value())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn write_portal_users(users: &[PortalUserCookie]) -> String {
    let json = serde_json::to_vec(users).expect("portal user cookie must be serializable");
    URL_SAFE_NO_PAD.encode(json)
}

pub fn upsert_portal_user(users: &mut Vec<PortalUserCookie>, value: PortalUserCookie) {
    users.retain(|entry| entry.portal_access != value.portal_access);
    users.push(value);
}

pub fn remove_portal_user(users: &mut Vec<PortalUserCookie>, portal_access: Option<Uuid>) {
    users.retain(|entry| entry.portal_access != portal_access);
}
