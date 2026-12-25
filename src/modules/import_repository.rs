use async_trait::async_trait;
use chrono::Utc;
use sea_orm::{ActiveModelTrait, ColumnTrait, DatabaseConnection, DatabaseTransaction, EntityTrait, QueryFilter, QueryOrder, Set};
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

    async fn save_import_mappings(
        &self,
        transaction: &DatabaseTransaction,
        module_uuid: Uuid,
        table_mappings: &[(Uuid, Uuid)],
        field_mappings: &[(Uuid, Uuid)],
    ) -> Result<Uuid, sea_orm::DbErr>;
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
    async fn save_import_mappings(
        &self,
        transaction: &DatabaseTransaction,
        module_uuid: Uuid,
        table_mappings: &[(Uuid, Uuid)],
        field_mappings: &[(Uuid, Uuid)],
    ) -> Result<Uuid, sea_orm::DbErr> {
        let import_uuid = Uuid::new_v4();
        module_imports::ActiveModel {
            uuid: Set(import_uuid),
            module_uuid: Set(module_uuid),
            created_at: Set(Utc::now().fixed_offset()),
        }
        .insert(transaction)
        .await?;

        for (original_uuid, created_uuid) in table_mappings {
            module_imported_tables::ActiveModel {
                uuid: Set(Uuid::new_v4()),
                module_import_uuid: Set(import_uuid),
                original_table_uuid: Set(*original_uuid),
                created_table_uuid: Set(*created_uuid),
            }
            .insert(transaction)
            .await?;
        }

        for (original_uuid, created_uuid) in field_mappings {
            module_imported_fields::ActiveModel {
                uuid: Set(Uuid::new_v4()),
                module_import_uuid: Set(import_uuid),
                original_field_uuid: Set(*original_uuid),
                created_field_uuid: Set(*created_uuid),
            }
            .insert(transaction)
            .await?;
        }

        Ok(import_uuid)
    }

}
