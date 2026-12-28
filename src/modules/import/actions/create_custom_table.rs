use async_trait::async_trait;
use uuid::Uuid;

use crate::{
    custom_tables::repository::CustomTableRepository,
    error::AppError,
    modules::{
        dto::ModuleImportTableDto,
        import_repository::ModuleImportRepository,
    },
};

use super::{procedure_error, table_matches};
use super::super::{
    action::ImportAction,
    context::PreviewContext,
    PreviewAction,
    RecordPreviewCounts,
    TableImportPreview,
};

#[derive(Clone, Debug)]
pub struct CreateCustomTable(pub ModuleImportTableDto);

#[async_trait]
impl<I, R> ImportAction<I, R> for CreateCustomTable
where
    I: ModuleImportRepository + Clone + Send + Sync,
    R: CustomTableRepository + Clone + Send + Sync,
{
    fn operation_name(&self) -> &'static str { "create_custom_table" }
    fn source_table_uuid(&self) -> Uuid { self.0.uuid }
    fn source_uuid(&self) -> Option<Uuid> { Some(self.0.uuid) }
    fn is_ignored(&self) -> bool { self.0.ignore }

    async fn preview(
        &self,
        context: &mut PreviewContext<'_, I, R>,
        index: usize,
    ) -> Result<(), AppError> {
        let data = &self.0;
        if context.table_indexes.contains_key(&data.uuid) {
            return Err(procedure_error(index, "table is declared more than once"));
        }

        let mapped_uuid = match context.latest_import_uuid {
            Some(import_uuid) => context.import_repository
                .find_table_mapping(import_uuid, data.uuid).await?,
            None => None,
        };

        // Prefer the mapping from the previous import; otherwise use the source UUID.
        let lookup_uuid = mapped_uuid.unwrap_or(data.uuid);
        let existing = context.table_service.find_table_with_fields(lookup_uuid).await?;

        let (target_uuid, action) = if data.ignore {
            (None, PreviewAction::Ignored)
        } else {
            match existing {
                Some(table) => {
                    let action = if table_matches(&table, &data.table) {
                        PreviewAction::Unchanged
                    } else {
                        PreviewAction::Update
                    };
                    (Some(table.uuid), action)
                }
                None => (None, PreviewAction::Create),
            }
        };

        if let Some(target_uuid) = target_uuid {
            context.state.map_table(data.uuid, target_uuid);
        }

        let table_index = context.preview.tables.len();
        context.table_indexes.insert(data.uuid, table_index);
        context.preview.tables.push(TableImportPreview {
            original_table_uuid: data.uuid,
            target_table_uuid: target_uuid,
            plural_name: data.table.plural_name.clone(),
            action,
            fields: Vec::new(),
            records: RecordPreviewCounts::default(),
        });

        Ok(())
    }
}
