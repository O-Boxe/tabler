use async_trait::async_trait;

use crate::{
    error::AppError,
    modules::dto::{ModuleImportFieldDto, ModuleImportOperationDto},
};

use super::{field_matches, procedure_error};
use super::super::{
    action::ImportAction,
    context::PreviewContext,
    FieldImportPreview,
    PreviewAction,
};

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CreateCustomTableField(pub ModuleImportFieldDto);

#[typetag::serde(name = "create_custom_table_field")]
#[async_trait]
impl ImportAction for CreateCustomTableField {
    fn operation_name(&self) -> &'static str { "create_custom_table_field" }

    fn to_dto(&self) -> ModuleImportOperationDto {
        ModuleImportOperationDto::CreateCustomTableField(self.0.clone())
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
