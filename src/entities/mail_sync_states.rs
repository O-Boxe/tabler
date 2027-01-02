use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "mail_sync_states")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub uuid: Uuid,
    pub account_uuid: Uuid,
    pub folder_uuid: Option<Uuid>,
    pub cursor: Option<String>,
    pub history_cursor: Option<String>,
    pub uid_validity: Option<i64>,
    pub uid_next: Option<i64>,
    pub status: String,
    pub last_started_at: Option<DateTimeWithTimeZone>,
    pub last_ping_at: Option<DateTimeWithTimeZone>,
    pub last_success_at: Option<DateTimeWithTimeZone>,
    pub last_error: Option<String>,
    pub processed_count: i64,
    pub metadata_processed_count: i64,
    pub content_processed_count: i64,
    pub page_count: i64,
    pub estimated_total: Option<i64>,
    pub current_phase: String,
    pub updated_at: DateTimeWithTimeZone,
}
#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}
impl ActiveModelBehavior for ActiveModel {}
