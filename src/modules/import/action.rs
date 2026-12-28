use async_trait::async_trait;
use uuid::Uuid;

use crate::{
    custom_tables::repository::CustomTableRepository,
    error::AppError,
    modules::import_repository::ModuleImportRepository,
};

use super::context::PreviewContext;

/// Common contract implemented by every module-import operation.
#[async_trait]
pub trait ImportAction<I, R>: Send + Sync
where
    I: ModuleImportRepository + Clone + Send + Sync,
    R: CustomTableRepository + Clone + Send + Sync,
{
    fn operation_name(&self) -> &'static str;
    fn source_table_uuid(&self) -> Uuid;
    fn source_uuid(&self) -> Option<Uuid>;
    fn is_ignored(&self) -> bool;

    async fn preview(
        &self,
        context: &mut PreviewContext<'_, I, R>,
        operation_index: usize,
    ) -> Result<(), AppError>;
}
