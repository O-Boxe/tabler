use std::collections::HashMap;

use uuid::Uuid;

use crate::{
    custom_tables::{
        records::CustomTableRecordService,
        repository::CustomTableRepository,
        service::CustomTableService,
    },
    error::AppError,
    modules::import_repository::ModuleImportRepository,
};

use super::{ModuleImportPreview, PreviewAction};

/// State shared by every operation during one module import.
#[derive(Debug, Default)]
pub struct ImportContext {
    table_mappings: HashMap<Uuid, Uuid>,
    field_mappings: HashMap<Uuid, Uuid>,
}

impl ImportContext {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn table_uuid(&self, source_uuid: Uuid) -> Option<Uuid> {
        self.table_mappings.get(&source_uuid).copied()
    }

    pub fn field_uuid(&self, source_uuid: Uuid) -> Option<Uuid> {
        self.field_mappings.get(&source_uuid).copied()
    }

    pub fn map_table(&mut self, source_uuid: Uuid, target_uuid: Uuid) {
        self.table_mappings.insert(source_uuid, target_uuid);
    }

    pub fn map_field(&mut self, source_uuid: Uuid, target_uuid: Uuid) {
        self.field_mappings.insert(source_uuid, target_uuid);
    }

    pub fn table_mappings(&self) -> &HashMap<Uuid, Uuid> {
        &self.table_mappings
    }

    pub fn field_mappings(&self) -> &HashMap<Uuid, Uuid> {
        &self.field_mappings
    }

    pub fn into_mappings(self) -> (Vec<(Uuid, Uuid)>, Vec<(Uuid, Uuid)>) {
        (
            self.table_mappings.into_iter().collect(),
            self.field_mappings.into_iter().collect(),
        )
    }
}

/// Operation-scoped view of the shared state while building a preview.
pub struct PreviewContext<'a, I, R>
where
    I: ModuleImportRepository + Clone,
    R: CustomTableRepository + Clone,
{
    pub import_repository: &'a I,
    pub table_service: &'a CustomTableService<R>,
    pub record_service: &'a CustomTableRecordService<R>,
    pub latest_import_uuid: Option<Uuid>,
    pub preview: &'a mut ModuleImportPreview,
    pub table_indexes: HashMap<Uuid, usize>,
    pub state: ImportContext,
}

impl<'a, I, R> PreviewContext<'a, I, R>
where
    I: ModuleImportRepository + Clone,
    R: CustomTableRepository + Clone,
{
    pub fn new(
        import_repository: &'a I,
        table_service: &'a CustomTableService<R>,
        record_service: &'a CustomTableRecordService<R>,
        latest_import_uuid: Option<Uuid>,
        preview: &'a mut ModuleImportPreview,
    ) -> Self {
        Self {
            import_repository,
            table_service,
            record_service,
            latest_import_uuid,
            preview,
            table_indexes: HashMap::new(),
            state: ImportContext::new(),
        }
    }

    pub fn table_index(
        &self,
        source_table_uuid: Uuid,
        index: usize,
        message: &str,
    ) -> Result<usize, AppError> {
        self.table_indexes.get(&source_table_uuid).copied().ok_or_else(|| {
            super::procedure_error(index, message)
        })
    }

    pub fn table_action(&self, table_index: usize) -> PreviewAction {
        self.preview.tables[table_index].action
    }
}
