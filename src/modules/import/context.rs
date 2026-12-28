use std::collections::HashMap;

use async_trait::async_trait;
use uuid::Uuid;

use crate::{
    custom_tables::{
        dto::{CustomFieldResponse, CustomTableResponse},
        records::{CustomTableRecordResponse, CustomTableRecordService},
        repository::CustomTableRepository,
        service::CustomTableService,
    },
    error::AppError,
    modules::import_repository::ModuleImportRepository,
};

use super::{ModuleImportPreview, PreviewAction};

#[async_trait]
pub trait PreviewServices: Send + Sync {
    async fn find_table_mapping(&self, import_uuid: Uuid, source_uuid: Uuid) -> Result<Option<Uuid>, AppError>;
    async fn find_field_mapping(&self, import_uuid: Uuid, source_uuid: Uuid) -> Result<Option<Uuid>, AppError>;
    async fn find_table(&self, uuid: Uuid) -> Result<Option<CustomTableResponse>, AppError>;
    async fn find_field(&self, uuid: Uuid) -> Result<Option<CustomFieldResponse>, AppError>;
    async fn find_record(&self, table_uuid: Uuid, record_id: &str) -> Result<Option<CustomTableRecordResponse>, AppError>;
}

pub struct PreviewServicesAdapter<'a, I, R> {
    pub import_repository: &'a I,
    pub table_service: &'a CustomTableService<R>,
    pub record_service: &'a CustomTableRecordService<R>,
}

#[async_trait]
impl<I, R> PreviewServices for PreviewServicesAdapter<'_, I, R>
where
    I: ModuleImportRepository + Clone + Send + Sync,
    R: CustomTableRepository + Clone + Send + Sync,
{
    async fn find_table_mapping(&self, import_uuid: Uuid, source_uuid: Uuid) -> Result<Option<Uuid>, AppError> {
        self.import_repository.find_table_mapping(import_uuid, source_uuid).await.map_err(AppError::from)
    }

    async fn find_field_mapping(&self, import_uuid: Uuid, source_uuid: Uuid) -> Result<Option<Uuid>, AppError> {
        self.import_repository.find_field_mapping(import_uuid, source_uuid).await.map_err(AppError::from)
    }

    async fn find_table(&self, uuid: Uuid) -> Result<Option<CustomTableResponse>, AppError> {
        self.table_service.find_table_with_fields(uuid).await
    }

    async fn find_field(&self, uuid: Uuid) -> Result<Option<CustomFieldResponse>, AppError> {
        self.table_service.find_field(uuid).await
    }

    async fn find_record(&self, table_uuid: Uuid, record_id: &str) -> Result<Option<CustomTableRecordResponse>, AppError> {
        self.record_service.find_record(table_uuid, record_id).await
    }
}

/// State shared by every operation during one module import.
#[derive(Debug, Default)]
pub struct ImportContext {
    table_mappings: HashMap<Uuid, Uuid>,
    field_mappings: HashMap<Uuid, Uuid>,
}

impl ImportContext {
    pub fn new() -> Self { Self::default() }
    pub fn table_uuid(&self, source_uuid: Uuid) -> Option<Uuid> { self.table_mappings.get(&source_uuid).copied() }
    pub fn field_uuid(&self, source_uuid: Uuid) -> Option<Uuid> { self.field_mappings.get(&source_uuid).copied() }
    pub fn map_table(&mut self, source_uuid: Uuid, target_uuid: Uuid) { self.table_mappings.insert(source_uuid, target_uuid); }
    pub fn map_field(&mut self, source_uuid: Uuid, target_uuid: Uuid) { self.field_mappings.insert(source_uuid, target_uuid); }
    pub fn table_mappings(&self) -> &HashMap<Uuid, Uuid> { &self.table_mappings }
    pub fn field_mappings(&self) -> &HashMap<Uuid, Uuid> { &self.field_mappings }
    pub fn into_mappings(self) -> (Vec<(Uuid, Uuid)>, Vec<(Uuid, Uuid)>) {
        (self.table_mappings.into_iter().collect(), self.field_mappings.into_iter().collect())
    }
}

/// Operation-scoped view of shared state. It is non-generic so actions are object-safe.
pub struct PreviewContext<'a> {
    pub services: &'a dyn PreviewServices,
    pub latest_import_uuid: Option<Uuid>,
    pub preview: &'a mut ModuleImportPreview,
    pub table_indexes: HashMap<Uuid, usize>,
    pub state: ImportContext,
}

impl PreviewContext<'_> {
    pub fn table_index(&self, source_table_uuid: Uuid, index: usize, message: &str) -> Result<usize, AppError> {
        self.table_indexes.get(&source_table_uuid).copied()
            .ok_or_else(|| super::procedure_error(index, message))
    }

    pub fn table_action(&self, table_index: usize) -> PreviewAction {
        self.preview.tables[table_index].action
    }
}
