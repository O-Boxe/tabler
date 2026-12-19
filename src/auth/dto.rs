use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ users::dto::UserResponse};

#[derive(Deserialize)]
pub struct LoginRequest {
    #[serde(alias = "login", alias = "identifier")]
    pub email: String,
    pub password: String,
}

#[derive(Serialize)]
pub struct LoginResponse {
    pub access_token: String,
    pub refresh_token: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct UserSessionResponse {
    pub user: SessionUserResponse,
    pub session: SessionResponse,
}

/// Identity attached to a session. Portal sessions use the custom-table
/// record id; admin sessions also expose the admin profile fields.
#[derive(Serialize, Clone, Debug)]
pub struct SessionUserResponse {
    pub id: i64,
    pub firstname: Option<String>,
    pub lastname: Option<String>,
    pub email: Option<String>,
}

impl From<UserResponse> for SessionUserResponse {
    fn from(user: UserResponse) -> Self {
        Self {
            id: i64::from(user.id),
            firstname: Some(user.firstname),
            lastname: Some(user.lastname),
            email: Some(user.email),
        }
    }
}

impl SessionUserResponse {
    pub fn portal_record(id: i64) -> Self {
        Self { id, firstname: None, lastname: None, email: None }
    }
}

#[derive(Deserialize)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct SessionResponse {
    pub id: Uuid,
    pub user_agent: Option<String>,
    pub os: Option<String>,
    pub browser: Option<String>,
    pub device: Option<String>,
    pub device_type: Option<String>,
    pub ip: Option<String>,
}
