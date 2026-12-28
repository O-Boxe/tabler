use async_trait::async_trait;
use serde_json::{Map, Value};

use crate::{
    error::AppError,
    modules::dto::{ModuleImportOperationDto, ModuleImportRecordDto},
};

use super::procedure_error;
use super::super::{action::ImportAction, context::{ExecuteContext, PreviewContext, TestContext}, PreviewAction, ModuleImportPreview};

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CreateCustomTableRecord(pub ModuleImportRecordDto);

#[typetag::serde(name = "create_custom_table_record")]
#[async_trait]
impl ImportAction for CreateCustomTableRecord {
    fn operation_name(&self) -> &'static str { "create_custom_table_record" }

    fn to_dto(&self) -> ModuleImportOperationDto {
        ModuleImportOperationDto::CreateCustomTableRecord(self.0.clone())
    }


    fn planned_action(&self, _preview: &ModuleImportPreview) -> PreviewAction {
        if self.0.ignore { PreviewAction::Ignored } else { PreviewAction::Create }
    }

    async fn test(&self, context: &mut TestContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        let data = &self.0;
        let table_preview = context.table_preview(data.table_uuid, index, "record table is missing from preview")?;
        if data.ignore || table_preview.action == PreviewAction::Ignored {
            context.attempted_action = Some(PreviewAction::Ignored);
            return Ok(PreviewAction::Ignored);
        }

        let target_table_uuid = context.table_uuid(data.table_uuid, index)?;
        let record_id = data.values.get("id")
            .map(value_to_record_id)
            .transpose()
            .map_err(|message| procedure_error(index, &message))?;
        let existing = match record_id.as_deref() {
            Some(id) => context.services.find_record(target_table_uuid, id).await?,
            None => None,
        };

        match existing {
            None => {
                context.attempted_action = Some(PreviewAction::Create);
                context.services.create_record(
                    target_table_uuid,
                    Value::Object(data.values.clone()),
                ).await?;
                Ok(PreviewAction::Create)
            }
            Some(existing) => {
                let incoming = without_id(&Value::Object(data.values.clone()));
                let current = without_id(&existing.values);
                if incoming == current {
                    context.attempted_action = Some(PreviewAction::Unchanged);
                    Ok(PreviewAction::Unchanged)
                } else {
                    context.attempted_action = Some(PreviewAction::Update);
                    let id = record_id.ok_or_else(|| procedure_error(index, "existing record has no id"))?;
                    context.services.update_record(target_table_uuid, id, incoming).await?;
                    Ok(PreviewAction::Update)
                }
            }
        }
    }


    async fn execute(&self, context: &mut ExecuteContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        let data = &self.0;
        let table_preview = context.table_preview(data.table_uuid, index, "record table is missing from preview")?;
        if data.ignore || table_preview.action == PreviewAction::Ignored {
            return Ok(PreviewAction::Ignored);
        }

        let target_table_uuid = context.table_uuid(data.table_uuid, index)?;
        let record_id = data.values.get("id").map(value_to_record_id).transpose()
            .map_err(|message| procedure_error(index, &message))?;
        let existing = match record_id.as_deref() {
            Some(id) => context.services.find_record(target_table_uuid, id).await?,
            None => None,
        };

        match existing {
            None => {
                context.services.create_record(
                    target_table_uuid,
                    Value::Object(data.values.clone()),
                ).await?;
                Ok(PreviewAction::Create)
            }
            Some(existing) => {
                let incoming = without_id(&Value::Object(data.values.clone()));
                let current = without_id(&existing.values);
                if incoming == current {
                    Ok(PreviewAction::Unchanged)
                } else {
                    let id = record_id.ok_or_else(|| procedure_error(index, "existing record has no id"))?;
                    context.services.update_record(target_table_uuid, id, incoming).await?;
                    Ok(PreviewAction::Update)
                }
            }
        }
    }

    async fn preview(&self, context: &mut PreviewContext<'_>, index: usize) -> Result<(), AppError> {
        let data = &self.0;
        let table_index = context.table_index(data.table_uuid, index, "record references a table that must be declared first")?;

        if data.ignore || context.table_action(table_index) == PreviewAction::Ignored {
            context.preview.tables[table_index].records.ignored += 1;
            return Ok(());
        }

        let Some(target_table_uuid) = context.state.table_uuid(data.table_uuid) else {
            context.preview.tables[table_index].records.create += 1;
            return Ok(());
        };

        let record_id = data.values.get("id").map(value_to_record_id).transpose()
            .map_err(|message| procedure_error(index, &message))?;
        let existing = match record_id {
            Some(record_id) => context.services.find_record(target_table_uuid, &record_id).await?,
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
