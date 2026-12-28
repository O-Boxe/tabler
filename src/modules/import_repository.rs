use async_trait::async_trait;
use chrono::Utc;
use sea_orm::{ActiveModelTrait, ColumnTrait, DatabaseConnection, DatabaseTransaction, EntityTrait, QueryFilter, QueryOrder, Set};
use uuid::Uuid;

use crate::entities::{module_imported_fields, module_imported_tables, module_imported_roles, module_imported_pdfs, module_imported_pdf_projection_mappings, module_imported_navigation_assets, module_imported_portal_accesses, module_imports};
use super::import::context::ImportMappings;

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
        import_uuid: Uuid,
        module_uuid: Uuid,
        result: serde_json::Value,
        mappings: &ImportMappings,
    ) -> Result<(), sea_orm::DbErr>;

    async fn find_imports(
        &self,
        module_uuid: Option<Uuid>,
    ) -> Result<Vec<module_imports::Model>, sea_orm::DbErr>;

    async fn find_import(
        &self,
        import_uuid: Uuid,
    ) -> Result<Option<module_imports::Model>, sea_orm::DbErr>;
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
        import_uuid: Uuid,
        module_uuid: Uuid,
        result: serde_json::Value,
        mappings: &ImportMappings,
    ) -> Result<(), sea_orm::DbErr> {
        module_imports::ActiveModel {
            uuid: Set(import_uuid),
            module_uuid: Set(module_uuid),
            created_at: Set(Utc::now().fixed_offset()),
            result: Set(result.into()),
        }
        .insert(transaction)
        .await?;

        for (original_uuid, created_uuid) in &mappings.tables {
            module_imported_tables::ActiveModel {
                uuid: Set(Uuid::new_v4()),
                module_import_uuid: Set(import_uuid),
                original_table_uuid: Set(*original_uuid),
                created_table_uuid: Set(*created_uuid),
            }
            .insert(transaction)
            .await?;
        }

        for (original_uuid, created_uuid) in &mappings.fields {
            module_imported_fields::ActiveModel {
                uuid: Set(Uuid::new_v4()),
                module_import_uuid: Set(import_uuid),
                original_field_uuid: Set(*original_uuid),
                created_field_uuid: Set(*created_uuid),
            }
            .insert(transaction)
            .await?;
        }

        for (original_uuid, created_uuid) in &mappings.roles {
            module_imported_roles::ActiveModel {
                uuid: Set(Uuid::new_v4()), module_import_uuid: Set(import_uuid),
                original_role_uuid: Set(*original_uuid), created_role_uuid: Set(*created_uuid),
            }.insert(transaction).await?;
        }
        for (original_uuid, created_uuid) in &mappings.pdfs {
            module_imported_pdfs::ActiveModel {
                uuid: Set(Uuid::new_v4()), module_import_uuid: Set(import_uuid),
                original_pdf_uuid: Set(*original_uuid), created_pdf_uuid: Set(*created_uuid),
            }.insert(transaction).await?;
        }
        for (original_uuid, created_uuid) in &mappings.pdf_projection_mappings {
            module_imported_pdf_projection_mappings::ActiveModel {
                uuid: Set(Uuid::new_v4()), module_import_uuid: Set(import_uuid),
                original_mapping_uuid: Set(*original_uuid), created_mapping_uuid: Set(*created_uuid),
            }.insert(transaction).await?;
        }

        for (asset_type, original_uuid, created_uuid) in &mappings.navigation_assets {
            module_imported_navigation_assets::ActiveModel {
                uuid: Set(Uuid::new_v4()),
                module_import_uuid: Set(import_uuid),
                asset_type: Set(asset_type.clone()),
                original_uuid: Set(*original_uuid),
                created_uuid: Set(*created_uuid),
            }.insert(transaction).await?;
        }

        for (original_uuid, created_uuid) in &mappings.portal_accesses {
            module_imported_portal_accesses::ActiveModel {
                uuid: Set(Uuid::new_v4()),
                module_import_uuid: Set(import_uuid),
                original_portal_access_uuid: Set(*original_uuid),
                created_portal_access_uuid: Set(*created_uuid),
            }.insert(transaction).await?;
        }

        Ok(())
    }

    async fn find_imports(
        &self,
        module_uuid: Option<Uuid>,
    ) -> Result<Vec<module_imports::Model>, sea_orm::DbErr> {
        let mut query = module_imports::Entity::find();
        if let Some(module_uuid) = module_uuid {
            query = query.filter(module_imports::Column::ModuleUuid.eq(module_uuid));
        }
        query
            .order_by_desc(module_imports::Column::CreatedAt)
            .order_by_desc(module_imports::Column::Uuid)
            .all(&self.db)
            .await
    }

    async fn find_import(
        &self,
        import_uuid: Uuid,
    ) -> Result<Option<module_imports::Model>, sea_orm::DbErr> {
        module_imports::Entity::find_by_id(import_uuid).one(&self.db).await
    }

}
