use async_trait::async_trait;
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::{
    custom_tables::repository::CustomTableRepository,
    error::AppError,
    modules::{
        dto::ModuleImportRecordDto,
        import_repository::ModuleImportRepository,
    },
};

use super::procedure_error;
use super::super::{
    action::ImportAction,
    context::PreviewContext,
    PreviewAction,
};

#[derive(Clone, Debug)]
pub struct CreateCustomTableRecord(pub ModuleImportRecordDto);

#[async_trait]
impl<I, R> ImportAction<I, R> for CreateCustomTableRecord
where
    I: ModuleImportRepository + Clone + Send + Sync,
    R: CustomTableRepository + Clone + Send + Sync,
{
    fn operation_name(&self) -> &'static str { "create_custom_table_record" }
    fn source_table_uuid(&self) -> Uuid { self.0.table_uuid }
    fn source_uuid(&self) -> Option<Uuid> { None }
    fn is_ignored(&self) -> bool { self.0.ignore }

    async fn preview(
        &self,
        context: &mut PreviewContext<'_, I, R>,
        index: usize,
    ) -> Result<(), AppError> {
        let data = &self.0;
        let table_index = context.table_index(data.table_uuid, index, "record references a table that must be declared first")?;

        if data.ignore || context.table_action(table_index) == PreviewAction::Ignored {
            context.preview.tables[table_index].records.ignored += 1;
            return Ok(());
        }

        let Some(target_table_uuid) = context.state.table_uuid(data.table_uuid) else {
            // The table is not present in the target yet; its records will be created.
            context.preview.tables[table_index].records.create += 1;
            return Ok(());
        };

        let record_id = data.values.get("id")
            .map(value_to_record_id)
            .transpose()
            .map_err(|message| procedure_error(index, &message))?;

        let existing = match record_id {
            Some(record_id) => context.record_service
                .find_record(target_table_uuid, &record_id).await?,
            None => None,
        };

        match existing {
            None => context.preview.tables[table_index].records.create += 1,
            Some(record) => {
                let incoming = without_id(&Value::Object(data.values.clone()));
                let current = without_id(&record.values);
                if incoming == current {
                    context.preview.tables[table_index].records.unchanged += 1;
                } else {
                    context.preview.tables[table_index].records.update += 1;
                }
            }
        }

        Ok(())
    }
}

fn value_to_record_id(value: &Value) -> Result<String, String> {
    match value {
        Value::String(value) => Ok(value.clone()),
        Value::Number(value) => Ok(value.to_string()),
        _ => Err("record id must be a string or number".into()),
    }
}

fn without_id(value: &Value) -> Value {
    let mut object: Map<String, Value> = value.as_object().cloned().unwrap_or_default();
    object.remove("id");
    Value::Object(object)
}
