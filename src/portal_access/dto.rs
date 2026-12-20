use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::entities::portal_access;

#[derive(Debug, Clone, Deserialize)]
pub struct SavePortalAccessRequest {
    pub table_uuid: Uuid,
    pub login_field_uuid: Uuid,
    pub firstname_field_uuid: Uuid,
    pub lastname_field_uuid: Uuid,
    pub email_field_uuid: Uuid,
    pub role_field_uuid: Uuid,
    pub access_field_uuid: Uuid,
}

#[derive(Debug, Clone, Serialize)]
pub struct PortalAccessResponse {
    pub uuid: Uuid,
    pub table_uuid: Uuid,
    pub login_field_uuid: Uuid,
    pub firstname_field_uuid: Uuid,
    pub lastname_field_uuid: Uuid,
    pub email_field_uuid: Uuid,
    pub role_field_uuid: Uuid,
    pub access_field_uuid: Uuid,
    pub created_at: chrono::DateTime<chrono::FixedOffset>,
    pub updated_at: chrono::DateTime<chrono::FixedOffset>,
}

impl From<portal_access::Model> for PortalAccessResponse {
    fn from(value: portal_access::Model) -> Self {
        Self {
            uuid: value.uuid,
            table_uuid: value.table_uuid,
            login_field_uuid: value.login_field_uuid,
            firstname_field_uuid: value.firstname_field_uuid,
            lastname_field_uuid: value.lastname_field_uuid,
            email_field_uuid: value.email_field_uuid,
            role_field_uuid: value.role_field_uuid,
            access_field_uuid: value.access_field_uuid,
            created_at: value.created_at,
            updated_at: value.updated_at,
        }
    }
}
