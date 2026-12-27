use uuid::Uuid;

use crate::{error::AppError, entities::pdf_documents};
use super::document_repository::PdfDocumentRepository;

#[derive(Clone)]
pub struct PdfDocumentService {
    repository: PdfDocumentRepository,
}

impl PdfDocumentService {
    pub fn new(repository: PdfDocumentRepository) -> Self {
        Self { repository }
    }

    pub async fn list(&self) -> Result<Vec<pdf_documents::Model>, AppError> {
        Ok(self.repository.list().await?)
    }

    pub async fn get(&self, uuid: Uuid) -> Result<pdf_documents::Model, AppError> {
        self.repository.find(uuid).await?
            .ok_or_else(|| AppError::Validation(format!("PDF document {uuid} not found")))
    }

    pub async fn create(
        &self,
        name: String,
        content: serde_json::Value,
    ) -> Result<pdf_documents::Model, AppError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(AppError::Validation("Le nom du document est obligatoire.".into()));
        }
        Ok(self.repository.create(name.to_owned(), content).await?)
    }

    pub async fn update(
        &self,
        uuid: Uuid,
        name: String,
        content: serde_json::Value,
    ) -> Result<pdf_documents::Model, AppError> {
        let model = self.get(uuid).await?;
        let name = name.trim();
        if name.is_empty() {
            return Err(AppError::Validation("Le nom du document est obligatoire.".into()));
        }
        Ok(self.repository.update(model, name.to_owned(), content).await?)
    }

    pub async fn delete(&self, uuid: Uuid) -> Result<(), AppError> {
        self.get(uuid).await?;
        self.repository.delete(uuid).await?;
        Ok(())
    }
}
