//! SeaORM entity for saved custom-table record views.

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "custom_table_views")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub uuid: Uuid,
    pub table_uuid: Uuid,
    pub name: String,
    #[sea_orm(column_type = "JsonBinary")]
    pub layout: Json,
    pub created_at: DateTimeWithTimeZone,
    pub updated_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(
        belongs_to = "super::custom_tables::Entity",
        from = "Column::TableUuid",
        to = "super::custom_tables::Column::Uuid",
        on_update = "Cascade",
        on_delete = "Cascade"
    )]
    CustomTables,
}

impl Related<super::custom_tables::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::CustomTables.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
