use async_trait::async_trait;
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder};
use uuid::Uuid;

use crate::entities::{module_imported_fields, module_imported_tables, module_imports};

#[async_trait]
pub trait ModuleImportRepository: Send + Sync {
    async fn find_latest_import_uuid(&self, module_uuid: Uuid) -> Result<Option<Uuid>, sea_orm::DbErr>;

    async fn find_table_mapping(
        &self,
        module_import_uuid: Uuid,
        original_table_uuid: Uuid,
    ) -> Result<Option<Uuid>, sea_orm::DbErr>;

    async fn find_field_mapping(
        &self,
        module_import_uuid: Uuid,
        original_field_uuid: Uuid,
    ) -> Result<Option<Uuid>, sea_orm::DbErr>;
}

#[derive(Clone)]
pub struct SeaOrmModuleImportRepository {
    db: DatabaseConnection,
}

impl SeaOrmModuleImportRepository {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }
}

#[async_trait]
impl ModuleImportRepository for SeaOrmModuleImportRepository {
    async fn find_latest_import_uuid(&self, module_uuid: Uuid) -> Result<Option<Uuid>, sea_orm::DbErr> {
        Ok(module_imports::Entity::find()
            .filter(module_imports::Column::ModuleUuid.eq(module_uuid))
            .order_by_desc(module_imports::Column::CreatedAt)
            .order_by_desc(module_imports::Column::Uuid)
            .one(&self.db)
            .await?
            .map(|import| import.uuid))
    }

    async fn find_table_mapping(
        &self,
        module_import_uuid: Uuid,
        original_table_uuid: Uuid,
    ) -> Result<Option<Uuid>, sea_orm::DbErr> {
        Ok(module_imported_tables::Entity::find()
            .filter(module_imported_tables::Column::ModuleImportUuid.eq(module_import_uuid))
            .filter(module_imported_tables::Column::OriginalTableUuid.eq(original_table_uuid))
            .one(&self.db)
            .await?
            .map(|mapping| mapping.created_table_uuid))
    }

    async fn find_field_mapping(
        &self,
        module_import_uuid: Uuid,
        original_field_uuid: Uuid,
    ) -> Result<Option<Uuid>, sea_orm::DbErr> {
        Ok(module_imported_fields::Entity::find()
            .filter(module_imported_fields::Column::ModuleImportUuid.eq(module_import_uuid))
            .filter(module_imported_fields::Column::OriginalFieldUuid.eq(original_field_uuid))
            .one(&self.db)
            .await?
            .map(|mapping| mapping.created_field_uuid))
    }
}
