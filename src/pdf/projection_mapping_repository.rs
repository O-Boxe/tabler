use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseConnection, DatabaseTransaction, EntityTrait, QueryFilter, QueryOrder, Set,
};
use uuid::Uuid;

use crate::entities::{custom_tables, pdf_documents, pdf_projection_mappings};

#[derive(Clone)]
pub struct PdfProjectionMappingRepository { db: DatabaseConnection }

impl PdfProjectionMappingRepository {
    pub fn new(db: DatabaseConnection) -> Self { Self { db } }

    pub async fn list(&self, table_uuid: Option<Uuid>, pdf_uuid: Option<Uuid>) -> Result<Vec<pdf_projection_mappings::Model>, sea_orm::DbErr> {
        let mut query = pdf_projection_mappings::Entity::find();
        if let Some(uuid) = table_uuid { query = query.filter(pdf_projection_mappings::Column::TableUuid.eq(uuid)); }
        if let Some(uuid) = pdf_uuid { query = query.filter(pdf_projection_mappings::Column::PdfUuid.eq(uuid)); }
        query.order_by_desc(pdf_projection_mappings::Column::UpdatedAt).all(&self.db).await
    }

    pub async fn find(&self, uuid: Uuid) -> Result<Option<pdf_projection_mappings::Model>, sea_orm::DbErr> {
        pdf_projection_mappings::Entity::find_by_id(uuid).one(&self.db).await
    }
    pub async fn table_exists(&self, uuid: Uuid) -> Result<bool, sea_orm::DbErr> {
        Ok(custom_tables::Entity::find_by_id(uuid).one(&self.db).await?.is_some())
    }
    pub async fn pdf_exists(&self, uuid: Uuid) -> Result<bool, sea_orm::DbErr> {
        Ok(pdf_documents::Entity::find_by_id(uuid).one(&self.db).await?.is_some())
    }
    pub async fn table_exists_in_transaction(&self, uuid: Uuid, transaction: &DatabaseTransaction) -> Result<bool, sea_orm::DbErr> {
        Ok(custom_tables::Entity::find_by_id(uuid).one(transaction).await?.is_some())
    }
    pub async fn pdf_exists_in_transaction(&self, uuid: Uuid, transaction: &DatabaseTransaction) -> Result<bool, sea_orm::DbErr> {
        Ok(pdf_documents::Entity::find_by_id(uuid).one(transaction).await?.is_some())
    }

    pub async fn create(&self, table_uuid: Uuid, pdf_uuid: Uuid, mapping: serde_json::Value) -> Result<pdf_projection_mappings::Model, sea_orm::DbErr> {
        let now = Utc::now().into();
        pdf_projection_mappings::ActiveModel {
            uuid: Set(Uuid::new_v4()), table_uuid: Set(table_uuid), pdf_uuid: Set(pdf_uuid), mapping: Set(mapping),
            created_at: Set(now), updated_at: Set(now),
        }.insert(&self.db).await
    }
    pub async fn create_in_transaction(
        &self, table_uuid: Uuid, pdf_uuid: Uuid, mapping: serde_json::Value, transaction: &DatabaseTransaction,
    ) -> Result<pdf_projection_mappings::Model, sea_orm::DbErr> {
        let now = Utc::now().into();
        pdf_projection_mappings::ActiveModel {
            uuid: Set(Uuid::new_v4()), table_uuid: Set(table_uuid), pdf_uuid: Set(pdf_uuid), mapping: Set(mapping),
            created_at: Set(now), updated_at: Set(now),
        }.insert(transaction).await
    }
    pub async fn update(&self, model: pdf_projection_mappings::Model, table_uuid: Uuid, pdf_uuid: Uuid, mapping: serde_json::Value) -> Result<pdf_projection_mappings::Model, sea_orm::DbErr> {
        let mut active: pdf_projection_mappings::ActiveModel = model.into();
        active.table_uuid = Set(table_uuid); active.pdf_uuid = Set(pdf_uuid); active.mapping = Set(mapping);
        active.updated_at = Set(Utc::now().into()); active.update(&self.db).await
    }
    pub async fn delete(&self, uuid: Uuid) -> Result<(), sea_orm::DbErr> {
        pdf_projection_mappings::Entity::delete_by_id(uuid).exec(&self.db).await?; Ok(())
    }
}
