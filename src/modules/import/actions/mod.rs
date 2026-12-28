mod create_custom_table;
mod create_custom_table_field;
mod create_custom_table_record;

pub use create_custom_table::CreateCustomTable;
pub use create_custom_table_field::CreateCustomTableField;
pub use create_custom_table_record::CreateCustomTableRecord;

use crate::modules::dto::ModuleImportOperationDto;

use super::{
    action::ImportAction,
    context::PreviewContext,
    field_matches,
    procedure_error,
    table_matches,
    ModuleImportPreview,
    PreviewAction,
};
use crate::{
    custom_tables::repository::CustomTableRepository,
    error::AppError,
    modules::import_repository::ModuleImportRepository,
};

/// Execute the preview behavior on the concrete operation type.
/// This is the only dispatch point between the wire DTO and domain actions.
pub async fn preview_operation<I, R>(
    operation: &ModuleImportOperationDto,
    context: &mut PreviewContext<'_, I, R>,
    index: usize,
) -> Result<(), AppError>
where
    I: ModuleImportRepository + Clone + Send + Sync,
    R: CustomTableRepository + Clone + Send + Sync,
{
    match operation {
        ModuleImportOperationDto::CreateCustomTable(data) => {
            CreateCustomTable(data.clone()).preview(context, index).await
        }
        ModuleImportOperationDto::CreateCustomTableField(data) => {
            CreateCustomTableField(data.clone()).preview(context, index).await
        }
        ModuleImportOperationDto::CreateCustomTableRecord(data) => {
            CreateCustomTableRecord(data.clone()).preview(context, index).await
        }
    }
}

#[allow(dead_code)]
fn _preview_types_are_shared(_: &ModuleImportPreview, _: PreviewAction) {}

pub(super) fn table_matches(
    existing: &crate::custom_tables::dto::CustomTableResponse,
    incoming: &crate::custom_tables::dto::CreateCustomTableRequest,
) -> bool {
    existing.plural_name == incoming.plural_name.trim()
        && existing.singular_name == incoming.singular_name.trim()
        && existing.symbol == incoming.symbol.trim()
}

pub(super) fn field_matches(
    existing: &crate::custom_tables::dto::CustomFieldResponse,
    incoming: &crate::custom_tables::dto::CreateCustomFieldRequest,
) -> bool {
    existing.name == incoming.name.trim()
        && incoming.normalized_name.as_ref().is_none_or(|name| existing.normalized_name == *name)
        && existing.field_type == incoming.field_type.as_str()
        && existing.is_unique == incoming.is_unique.unwrap_or(false)
        && existing.is_required == incoming.is_required.unwrap_or(false)
        && existing.props == incoming.props.clone().unwrap_or_else(|| serde_json::json!({}))
}

pub(super) fn procedure_error(index: usize, message: &str) -> AppError {
    AppError::Validation(format!("operation {}: {}", index + 1, message))
}
