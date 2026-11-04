use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ users::dto::UserResponse};

#[derive(Deserialize)]
pub struct LoginRequest {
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
    pub user: UserResponse,
    pub session: SessionResponse,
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