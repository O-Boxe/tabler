use chrono::{DateTime, FixedOffset};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Serialize)]
pub struct PortalInvitationResponse {
    pub uuid: Uuid,
    pub portal_access_uuid: Uuid,
    pub record_id: i64,
    pub creation_code: String,
    pub expires_at: DateTime<FixedOffset>,
}

#[derive(Debug, Deserialize)]
pub struct CreatePortalPasswordRequest {
    pub identifier: String,
    pub creation_code: String,
    pub password: String,
}
