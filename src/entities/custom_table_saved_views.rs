//! Saved display views for custom tables.
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "custom_table_saved_views")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub uuid: Uuid,
    pub table_uuid: Uuid,
    pub view_type: String,
    pub name: String,
    #[sea_orm(column_type = "JsonBinary")]
    pub config: Json,
    pub created_at: DateTimeWithTimeZone,
    pub updated_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(belongs_to = "super::custom_tables::Entity", from = "Column::TableUuid", to = "super::custom_tables::Column::Uuid", on_delete = "Cascade")]
    CustomTables,
}

impl Related<super::custom_tables::Entity> for Entity {
    fn to() -> RelationDef { Relation::CustomTables.def() }
}

impl ActiveModelBehavior for ActiveModel {}
