use async_trait::async_trait;
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use uuid::Uuid;

use crate::entities::{imported_custom_table_fields, imported_custom_tables};

#[async_trait]
pub trait ModuleImportRepository: Send + Sync {
    async fn find_table_mapping(
        &self,
        module_uuid: Uuid,
        original_table_uuid: Uuid,
    ) -> Result<Option<Uuid>, sea_orm::DbErr>;

    async fn find_field_mapping(
        &self,
        module_uuid: Uuid,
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
    async fn find_table_mapping(
        &self,
        module_uuid: Uuid,
        original_table_uuid: Uuid,
    ) -> Result<Option<Uuid>, sea_orm::DbErr> {
        Ok(imported_custom_tables::Entity::find()
            .filter(imported_custom_tables::Column::ModuleUuid.eq(module_uuid))
            .filter(imported_custom_tables::Column::OriginalTableUuid.eq(original_table_uuid))
            .one(&self.db)
            .await?
            .map(|mapping| mapping.created_table_uuid))
    }

    async fn find_field_mapping(
        &self,
        module_uuid: Uuid,
        original_field_uuid: Uuid,
    ) -> Result<Option<Uuid>, sea_orm::DbErr> {
        Ok(imported_custom_table_fields::Entity::find()
            .filter(imported_custom_table_fields::Column::ModuleUuid.eq(module_uuid))
            .filter(imported_custom_table_fields::Column::OriginalFieldUuid.eq(original_field_uuid))
            .one(&self.db)
            .await?
            .map(|mapping| mapping.created_field_uuid))
    }
}
