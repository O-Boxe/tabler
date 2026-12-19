//! SeaORM entity for sessions issued for a configured data portal.

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "portal_access_sessions")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub uuid: Uuid,
    pub portal_access_uuid: Uuid,
    pub subject_record_id: i64,
    pub access_token_hash: String,
    pub previous_access_token_hash: Option<String>,
    pub access_token_expires_at: DateTimeWithTimeZone,
    pub refresh_token_hash: String,
    pub previous_refresh_token_hash: Option<String>,
    pub refresh_token_expires_at: DateTimeWithTimeZone,
    pub user_agent: Option<String>,
    pub os: Option<String>,
    pub browser: Option<String>,
    pub device: Option<String>,
    pub device_type: Option<String>,
    pub ip: Option<String>,
    pub initial_signature: String,
    pub last_seen_at: DateTimeWithTimeZone,
    pub revoked_at: Option<DateTimeWithTimeZone>,
    pub created_at: DateTimeWithTimeZone,
    pub updated_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
