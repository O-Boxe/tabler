use async_trait::async_trait;
use uuid::Uuid;

use crate::{
    custom_tables::repository::CustomTableRepository,
    error::AppError,
    modules::{
        dto::ModuleImportFieldDto,
        import_repository::ModuleImportRepository,
    },
};

use super::{field_matches, procedure_error};
use super::super::{
    action::ImportAction,
    context::PreviewContext,
    FieldImportPreview,
    PreviewAction,
};

#[derive(Clone, Debug)]
pub struct CreateCustomTableField(pub ModuleImportFieldDto);

#[async_trait]
impl<I, R> ImportAction<I, R> for CreateCustomTableField
where
    I: ModuleImportRepository + Clone + Send + Sync,
    R: CustomTableRepository + Clone + Send + Sync,
{
    fn operation_name(&self) -> &'static str { "create_custom_table_field" }
    fn source_table_uuid(&self) -> Uuid { self.0.table_uuid }
    fn source_uuid(&self) -> Option<Uuid> { Some(self.0.uuid) }
    fn is_ignored(&self) -> bool { self.0.ignore }

    async fn preview(
        &self,
        context: &mut PreviewContext<'_, I, R>,
        index: usize,
    ) -> Result<(), AppError> {
        let data = &self.0;
        let table_index = context.table_index(data.table_uuid, index, "field references a table that must be declared first")?;

        if data.ignore || context.table_action(table_index) == PreviewAction::Ignored {
            context.preview.tables[table_index].fields.push(FieldImportPreview {
                original_field_uuid: data.uuid,
                target_field_uuid: None,
                name: data.field.name.clone(),
                action: PreviewAction::Ignored,
            });
            return Ok(());
        }

        data.field.validate()
            .map_err(|error| procedure_error(index, &error.to_string()))?;

        let mapped_uuid = match context.latest_import_uuid {
            Some(import_uuid) => context.import_repository
                .find_field_mapping(import_uuid, data.uuid).await?,
            None => None,
        };
        let lookup_uuid = mapped_uuid.unwrap_or(data.uuid);
        let existing = context.table_service.find_field(lookup_uuid).await?;
        let target_table_uuid = context.state.table_uuid(data.table_uuid);

        let (target_field_uuid, action) = match existing {
            Some(field) if Some(field.table_uuid) == target_table_uuid => {
                let action = if field_matches(&field, &data.field) {
                    PreviewAction::Unchanged
                } else {
                    PreviewAction::Update
                };
                (Some(field.uuid), action)
            }
            _ if target_table_uuid.is_none() && data.field.field_type.as_str() == "id" => {
                (None, PreviewAction::Unchanged)
            }
            _ => (None, PreviewAction::Create),
        };

        context.preview.tables[table_index].fields.push(FieldImportPreview {
            original_field_uuid: data.uuid,
            target_field_uuid,
            name: data.field.name.clone(),
            action,
        });

        Ok(())
    }
}
