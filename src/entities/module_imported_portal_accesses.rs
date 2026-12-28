use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "module_imported_portal_accesses")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub uuid: Uuid,
    pub module_import_uuid: Uuid,
    pub original_portal_access_uuid: Uuid,
    pub created_portal_access_uuid: Uuid,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(
        belongs_to = "super::module_imports::Entity",
        from = "Column::ModuleImportUuid",
        to = "super::module_imports::Column::Uuid",
        on_update = "Cascade",
        on_delete = "Cascade"
    )]
    ModuleImports,
}

impl Related<super::module_imports::Entity> for Entity {
    fn to() -> RelationDef { Relation::ModuleImports.def() }
}

impl ActiveModelBehavior for ActiveModel {}
