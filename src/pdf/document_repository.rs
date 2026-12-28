use chrono::Utc;
use sea_orm::{ActiveModelTrait, DatabaseConnection, DatabaseTransaction, EntityTrait, QueryOrder, Set};
use uuid::Uuid;

use crate::entities::pdf_documents;

#[derive(Clone)]
pub struct PdfDocumentRepository { db: DatabaseConnection }

impl PdfDocumentRepository {
    pub fn new(db: DatabaseConnection) -> Self { Self { db } }

    pub async fn list(&self) -> Result<Vec<pdf_documents::Model>, sea_orm::DbErr> {
        pdf_documents::Entity::find().order_by_desc(pdf_documents::Column::UpdatedAt).all(&self.db).await
    }

    pub async fn find(&self, uuid: Uuid) -> Result<Option<pdf_documents::Model>, sea_orm::DbErr> {
        pdf_documents::Entity::find_by_id(uuid).one(&self.db).await
    }

    pub async fn create(&self, name: String, content: serde_json::Value) -> Result<pdf_documents::Model, sea_orm::DbErr> {
        let now = Utc::now().into();
        pdf_documents::ActiveModel {
            uuid: Set(Uuid::new_v4()), name: Set(name), content: Set(content),
            created_at: Set(now), updated_at: Set(now),
        }.insert(&self.db).await
    }

    pub async fn create_in_transaction(
        &self, name: String, content: serde_json::Value, transaction: &DatabaseTransaction,
    ) -> Result<pdf_documents::Model, sea_orm::DbErr> {
        let now = Utc::now().into();
        pdf_documents::ActiveModel {
            uuid: Set(Uuid::new_v4()), name: Set(name), content: Set(content),
            created_at: Set(now), updated_at: Set(now),
        }.insert(transaction).await
    }

    pub async fn update(&self, model: pdf_documents::Model, name: String, content: serde_json::Value) -> Result<pdf_documents::Model, sea_orm::DbErr> {
        let mut active: pdf_documents::ActiveModel = model.into();
        active.name = Set(name); active.content = Set(content); active.updated_at = Set(Utc::now().into());
        active.update(&self.db).await
    }

    pub async fn delete(&self, uuid: Uuid) -> Result<(), sea_orm::DbErr> {
        pdf_documents::Entity::delete_by_id(uuid).exec(&self.db).await?; Ok(())
    }
}
