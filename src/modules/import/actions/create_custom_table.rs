use async_trait::async_trait;

use crate::{
    error::AppError,
    modules::dto::{ModuleImportOperationDto, ModuleImportTableDto},
};

use super::{procedure_error, table_matches};
use super::super::{
    action::ImportAction,
    context::{ExecuteContext, PreviewContext, TestContext},
    PreviewAction,
    RecordPreviewCounts,
    TableImportPreview,
    ModuleImportPreview,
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


    fn planned_action(&self, preview: &ModuleImportPreview) -> PreviewAction {
        preview.tables.iter()
            .find(|table| table.original_table_uuid == self.0.uuid)
            .map(|table| table.action)
            .unwrap_or(PreviewAction::Ignored)
    }

    async fn test(&self, context: &mut TestContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        let data = &self.0;
        let table_preview = context.table_preview(data.uuid, index, "table is missing from preview")?;
        let action = table_preview.action;
        context.attempted_action = Some(action);
        match action {
            PreviewAction::Ignored => Ok(PreviewAction::Ignored),
            PreviewAction::Create => {
                let table = context.services.create_table(data.table.clone()).await?;
                context.resolved_tables.insert(data.uuid, table.uuid);
                Ok(PreviewAction::Create)
            }
            PreviewAction::Update => {
                let target_uuid = table_preview.target_table_uuid
                    .ok_or_else(|| procedure_error(index, "preview has no target table UUID"))?;
                let table = context.services.update_table(
                    target_uuid,
                    crate::custom_tables::dto::UpdateCustomTableRequest {
                        plural_name: Some(data.table.plural_name.clone()),
                        singular_name: Some(data.table.singular_name.clone()),
                        symbol: Some(data.table.symbol.clone()),
                    },
                ).await?;
                context.resolved_tables.insert(data.uuid, table.uuid);
                Ok(PreviewAction::Update)
            }
            PreviewAction::Unchanged => {
                let target_uuid = table_preview.target_table_uuid
                    .ok_or_else(|| procedure_error(index, "preview has no target table UUID"))?;
                context.resolved_tables.insert(data.uuid, target_uuid);
                Ok(PreviewAction::Unchanged)
            }
        }
    }


    async fn execute(&self, context: &mut ExecuteContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        let data = &self.0;
        let table_preview = context.table_preview(data.uuid, index, "table is missing from preview")?;
        match table_preview.action {
            PreviewAction::Ignored => Ok(PreviewAction::Ignored),
            PreviewAction::Create => {
                let table = context.services.create_table(data.table.clone()).await?;
                context.state.map_table(data.uuid, table.uuid);
                Ok(PreviewAction::Create)
            }
            PreviewAction::Update => {
                let target_uuid = table_preview.target_table_uuid
                    .ok_or_else(|| procedure_error(index, "preview has no target table UUID"))?;
                let table = context.services.update_table(
                    target_uuid,
                    crate::custom_tables::dto::UpdateCustomTableRequest {
                        plural_name: Some(data.table.plural_name.clone()),
                        singular_name: Some(data.table.singular_name.clone()),
                        symbol: Some(data.table.symbol.clone()),
                    },
                ).await?;
                context.state.map_table(data.uuid, table.uuid);
                Ok(PreviewAction::Update)
            }
            PreviewAction::Unchanged => {
                let target_uuid = table_preview.target_table_uuid
                    .ok_or_else(|| procedure_error(index, "preview has no target table UUID"))?;
                context.state.map_table(data.uuid, target_uuid);
                Ok(PreviewAction::Unchanged)
            }
        }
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
