use uuid::Uuid;
use sea_orm::DatabaseTransaction;

use crate::{entities::pdf_projection_mappings, error::AppError};
use super::projection_mapping_repository::PdfProjectionMappingRepository;

#[derive(Clone)]
pub struct PdfProjectionMappingService { repository: PdfProjectionMappingRepository }

impl PdfProjectionMappingService {
    pub fn new(repository: PdfProjectionMappingRepository) -> Self { Self { repository } }
    pub async fn list(&self, table_uuid: Option<Uuid>, pdf_uuid: Option<Uuid>) -> Result<Vec<pdf_projection_mappings::Model>, AppError> {
        Ok(self.repository.list(table_uuid, pdf_uuid).await?)
    }
    pub async fn get(&self, uuid: Uuid) -> Result<pdf_projection_mappings::Model, AppError> {
        self.repository.find(uuid).await?.ok_or_else(|| AppError::Validation(format!("PDF projection mapping {uuid} not found")))
    }
    pub async fn create(&self, table_uuid: Uuid, pdf_uuid: Uuid, mapping: serde_json::Value) -> Result<pdf_projection_mappings::Model, AppError> {
        self.validate(table_uuid, pdf_uuid, &mapping).await?;
        Ok(self.repository.create(table_uuid, pdf_uuid, mapping).await?)
    }
    pub async fn create_in_transaction(
        &self, table_uuid: Uuid, pdf_uuid: Uuid, mapping: serde_json::Value, transaction: &DatabaseTransaction,
    ) -> Result<pdf_projection_mappings::Model, AppError> {
        self.validate_in_transaction(table_uuid, pdf_uuid, &mapping, transaction).await?;
        Ok(self.repository.create_in_transaction(table_uuid, pdf_uuid, mapping, transaction).await?)
    }
    pub async fn update(&self, uuid: Uuid, table_uuid: Uuid, pdf_uuid: Uuid, mapping: serde_json::Value) -> Result<pdf_projection_mappings::Model, AppError> {
        self.validate(table_uuid, pdf_uuid, &mapping).await?;
        let model = self.get(uuid).await?;
        Ok(self.repository.update(model, table_uuid, pdf_uuid, mapping).await?)
    }
    pub async fn delete(&self, uuid: Uuid) -> Result<(), AppError> {
        self.get(uuid).await?; self.repository.delete(uuid).await?; Ok(())
    }
    fn validate_mapping(mapping: &serde_json::Value) -> Result<(), AppError> {
        if !mapping.is_object() { return Err(AppError::Validation("Le mapping doit être un objet JSON.".into())); }
        Ok(())
    }
    async fn validate(&self, table_uuid: Uuid, pdf_uuid: Uuid, mapping: &serde_json::Value) -> Result<(), AppError> {
        Self::validate_mapping(mapping)?;
        if !self.repository.table_exists(table_uuid).await? { return Err(AppError::Validation(format!("Custom table {table_uuid} not found"))); }
        if !self.repository.pdf_exists(pdf_uuid).await? { return Err(AppError::Validation(format!("PDF document {pdf_uuid} not found"))); }
        Ok(())
    }
    async fn validate_in_transaction(&self, table_uuid: Uuid, pdf_uuid: Uuid, mapping: &serde_json::Value, transaction: &DatabaseTransaction) -> Result<(), AppError> {
        Self::validate_mapping(mapping)?;
        if !self.repository.table_exists_in_transaction(table_uuid, transaction).await? { return Err(AppError::Validation(format!("Custom table {table_uuid} not found"))); }
        if !self.repository.pdf_exists_in_transaction(pdf_uuid, transaction).await? { return Err(AppError::Validation(format!("PDF document {pdf_uuid} not found"))); }
        Ok(())
    }
}
