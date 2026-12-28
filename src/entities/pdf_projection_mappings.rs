//! SeaORM entity for PDF projection mappings.

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "pdf_projection_mappings")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub uuid: Uuid,
    pub table_uuid: Uuid,
    pub pdf_uuid: Uuid,
    #[sea_orm(column_type = "JsonBinary")]
    pub mapping: Json,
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
    #[sea_orm(
        belongs_to = "super::pdf_documents::Entity",
        from = "Column::PdfUuid",
        to = "super::pdf_documents::Column::Uuid",
        on_update = "Cascade",
        on_delete = "Cascade"
    )]
    PdfDocuments,
}

impl Related<super::custom_tables::Entity> for Entity {
    fn to() -> RelationDef { Relation::CustomTables.def() }
}

impl Related<super::pdf_documents::Entity> for Entity {
    fn to() -> RelationDef { Relation::PdfDocuments.def() }
}

impl ActiveModelBehavior for ActiveModel {}
