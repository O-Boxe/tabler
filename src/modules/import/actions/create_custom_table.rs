use async_trait::async_trait;

use crate::{
    error::AppError,
    modules::dto::{ModuleImportOperationDto, ModuleImportTableDto},
};

use super::{procedure_error, table_matches};
use super::super::{
    action::ImportAction,
    context::PreviewContext,
    PreviewAction,
    RecordPreviewCounts,
    TableImportPreview,
};

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CreateCustomTable(pub ModuleImportTableDto);

#[typetag::serde(name = "create_custom_table")]
#[async_trait]
impl ImportAction for CreateCustomTable {
    fn operation_name(&self) -> &'static str { "create_custom_table" }

    fn to_dto(&self) -> ModuleImportOperationDto {
        ModuleImportOperationDto::CreateCustomTable(self.0.clone())
    }

    async fn preview(&self, context: &mut PreviewContext<'_>, index: usize) -> Result<(), AppError> {
        let data = &self.0;
        if context.table_indexes.contains_key(&data.uuid) {
            return Err(procedure_error(index, "table is declared more than once"));
        }

        let mapped_uuid = match context.latest_import_uuid {
            Some(import_uuid) => context.services.find_table_mapping(import_uuid, data.uuid).await?,
            None => None,
        };
        let existing = context.services.find_table(mapped_uuid.unwrap_or(data.uuid)).await?;

        let (target_uuid, action) = if data.ignore {
            (None, PreviewAction::Ignored)
        } else {
            match existing {
                Some(table) => {
                    let action = if table_matches(&table, &data.table) { PreviewAction::Unchanged } else { PreviewAction::Update };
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
