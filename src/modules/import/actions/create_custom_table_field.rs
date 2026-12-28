use async_trait::async_trait;

use crate::{
    error::AppError,
    modules::dto::ModuleImportFieldDto,
};

use super::{field_matches, procedure_error};
use super::super::{
    action::ImportAction,
    context::{ExecuteContext, PreviewContext, TestContext},
    FieldImportPreview,
    PreviewAction,
    ModuleImportPreview,
};

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CreateCustomTableField(pub ModuleImportFieldDto);

#[typetag::serde(name = "create_custom_table_field")]
#[async_trait]
impl ImportAction for CreateCustomTableField {
    fn operation_name(&self) -> &'static str { "create_custom_table_field" }


    fn planned_action(&self, preview: &ModuleImportPreview) -> PreviewAction {
        preview.tables.iter()
            .find(|table| table.original_table_uuid == self.0.table_uuid)
            .and_then(|table| table.fields.iter().find(|field| field.original_field_uuid == self.0.uuid))
            .map(|field| field.action)
            .unwrap_or(PreviewAction::Ignored)
    }

    async fn test(&self, context: &mut TestContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        let data = &self.0;
        let table_preview = context.table_preview(data.table_uuid, index, "field table is missing from preview")?;
        let field_preview = table_preview.fields.iter()
            .find(|field| field.original_field_uuid == data.uuid)
            .ok_or_else(|| procedure_error(index, "field is missing from preview"))?;

        if field_preview.action == PreviewAction::Ignored {
            context.attempted_action = Some(PreviewAction::Ignored);
            return Ok(PreviewAction::Ignored);
        }

        context.attempted_action = Some(field_preview.action);

        let target_table_uuid = context.table_uuid(data.table_uuid, index)?;
        match field_preview.action {
            PreviewAction::Ignored => Ok(PreviewAction::Ignored),
            PreviewAction::Create => {
                let field = context.services.create_field(target_table_uuid, data.field.clone()).await?;
                context.resolved_fields.insert(data.uuid, field.uuid);
                Ok(PreviewAction::Create)
            }
            PreviewAction::Update => {
                let target_field_uuid = field_preview.target_field_uuid
                    .ok_or_else(|| procedure_error(index, "preview has no target field UUID"))?;
                let mut field = data.clone();
                field.uuid = target_field_uuid;
                let field = context.services.update_field(&field).await?;
                context.resolved_fields.insert(data.uuid, field.uuid);
                Ok(PreviewAction::Update)
            }
            PreviewAction::Unchanged => {
                if data.field.field_type.as_str() == "id" {
                    let table = context.services.get_table(target_table_uuid).await?;
                    if !table.custom_fields.unwrap_or_default().iter()
                        .any(|field| field.normalized_name == "id")
                    {
                        return Err(procedure_error(index, "created table has no id field"));
                    }
                }
                let target_uuid = field_preview.target_field_uuid.ok_or_else(|| procedure_error(index, "preview has no target field UUID"))?;
                context.resolved_fields.insert(data.uuid, target_uuid);
                Ok(PreviewAction::Unchanged)
            }
        }
    }


    async fn execute(&self, context: &mut ExecuteContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        let data = &self.0;
        let table_preview = context.table_preview(data.table_uuid, index, "field table is missing from preview")?;
        let field_preview = table_preview.fields.iter()
            .find(|field| field.original_field_uuid == data.uuid)
            .ok_or_else(|| procedure_error(index, "field is missing from preview"))?;

        if field_preview.action == PreviewAction::Ignored {
            return Ok(PreviewAction::Ignored);
        }

        let target_table_uuid = context.table_uuid(data.table_uuid, index)?;
        let target_field = match field_preview.action {
            PreviewAction::Ignored => return Ok(PreviewAction::Ignored),
            PreviewAction::Create if data.field.field_type.as_str() == "id" => {
                let table = context.services.get_table(target_table_uuid).await?;
                table.custom_fields.unwrap_or_default().into_iter()
                    .find(|field| field.normalized_name == "id")
                    .ok_or_else(|| procedure_error(index, "created table has no id field"))?
            }
            PreviewAction::Create => context.services.create_field(target_table_uuid, data.field.clone()).await?,
            PreviewAction::Update => {
                let target_field_uuid = field_preview.target_field_uuid
                    .ok_or_else(|| procedure_error(index, "preview has no target field UUID"))?;
                let mut field = data.clone();
                field.uuid = target_field_uuid;
                context.services.update_field(&field).await?
            }
            PreviewAction::Unchanged if data.field.field_type.as_str() == "id" => {
                let table = context.services.get_table(target_table_uuid).await?;
                table.custom_fields.unwrap_or_default().into_iter()
                    .find(|field| field.normalized_name == "id")
                    .ok_or_else(|| procedure_error(index, "created table has no id field"))?
            }
            PreviewAction::Unchanged => {
                let target_field_uuid = field_preview.target_field_uuid
                    .ok_or_else(|| procedure_error(index, "preview has no target field UUID"))?;
                context.services.find_field(target_field_uuid).await?
                    .ok_or_else(|| procedure_error(index, "target field no longer exists"))?
            }
        };
        context.state.map_field(data.uuid, target_field.uuid);
        if data.field.field_type.as_str() == "id" && field_preview.action == PreviewAction::Create {
            Ok(PreviewAction::Unchanged)
        } else {
            Ok(field_preview.action)
        }
    }

    async fn preview(&self, context: &mut PreviewContext<'_>, index: usize) -> Result<(), AppError> {
        let data = &self.0;
        let table_index = context.table_index(data.table_uuid, index, "field references a table that must be declared first")?;

        if data.ignore || context.table_action(table_index) == PreviewAction::Ignored {
            context.preview.tables[table_index].fields.push(FieldImportPreview {
                original_field_uuid: data.uuid, target_field_uuid: None,
                name: data.field.name.clone(), action: PreviewAction::Ignored,
            });
            return Ok(());
        }

        data.field.validate().map_err(|error| procedure_error(index, &error.to_string()))?;
        let mapped_uuid = match context.latest_import_uuid {
            Some(import_uuid) => context.services.find_field_mapping(import_uuid, data.uuid).await?,
            None => None,
        };
        let existing = context.services.find_field(mapped_uuid.unwrap_or(data.uuid)).await?;
        let target_table_uuid = context.state.table_uuid(data.table_uuid);

        let (target_field_uuid, action) = match existing {
            Some(field) if Some(field.table_uuid) == target_table_uuid => {
                let action = if field_matches(&field, &data.field) { PreviewAction::Unchanged } else { PreviewAction::Update };
                (Some(field.uuid), action)
            }
            _ if target_table_uuid.is_none() && data.field.field_type.as_str() == "id" => (None, PreviewAction::Unchanged),
            _ => (None, PreviewAction::Create),
        };

        context.preview.tables[table_index].fields.push(FieldImportPreview {
            original_field_uuid: data.uuid, target_field_uuid,
            name: data.field.name.clone(), action,
        });
        Ok(())
    }
}
