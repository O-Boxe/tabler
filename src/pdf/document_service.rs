use uuid::Uuid;
use sea_orm::DatabaseTransaction;

use crate::{error::AppError, entities::pdf_documents};
use super::document_repository::PdfDocumentRepository;

#[derive(Clone)]
pub struct PdfDocumentService { repository: PdfDocumentRepository }

impl PdfDocumentService {
    pub fn new(repository: PdfDocumentRepository) -> Self { Self { repository } }
    pub async fn list(&self) -> Result<Vec<pdf_documents::Model>, AppError> { Ok(self.repository.list().await?) }
    pub async fn get(&self, uuid: Uuid) -> Result<pdf_documents::Model, AppError> {
        self.repository.find(uuid).await?.ok_or_else(|| AppError::Validation(format!("PDF document {uuid} not found")))
    }
    fn validate_name(name: String) -> Result<String, AppError> {
        let name = name.trim();
        if name.is_empty() { return Err(AppError::Validation("Le nom du document est obligatoire.".into())); }
        Ok(name.to_owned())
    }
    pub async fn create(&self, name: String, content: serde_json::Value) -> Result<pdf_documents::Model, AppError> {
        Ok(self.repository.create(Self::validate_name(name)?, content).await?)
    }
    pub async fn create_in_transaction(
        &self, name: String, content: serde_json::Value, transaction: &DatabaseTransaction,
    ) -> Result<pdf_documents::Model, AppError> {
        Ok(self.repository.create_in_transaction(Self::validate_name(name)?, content, transaction).await?)
    }
    pub async fn update(&self, uuid: Uuid, name: String, content: serde_json::Value) -> Result<pdf_documents::Model, AppError> {
        let model = self.get(uuid).await?;
        Ok(self.repository.update(model, Self::validate_name(name)?, content).await?)
    }
    pub async fn delete(&self, uuid: Uuid) -> Result<(), AppError> {
        self.get(uuid).await?; self.repository.delete(uuid).await?; Ok(())
    }
}
