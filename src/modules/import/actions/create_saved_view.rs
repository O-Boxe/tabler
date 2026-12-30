use async_trait::async_trait;
use serde_json::Value;
use uuid::Uuid;

use crate::{
    error::AppError,
    modules::dto::ModuleImportSavedViewDto,
};

use super::{
    procedure_error,
    super::{
        action::ImportAction,
        context::{ExecuteContext, PreviewContext, TestContext},
        ModuleImportPreview,
        PreviewAction,
    },
};

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CreateSavedView(pub ModuleImportSavedViewDto);

#[typetag::serde(name = "create_saved_view")]
#[async_trait]
impl ImportAction for CreateSavedView {
    fn operation_name(&self) -> &'static str { "create_saved_view" }

    fn planned_action(&self, _: &ModuleImportPreview) -> PreviewAction {
        if self.0.ignore { PreviewAction::Ignored } else { PreviewAction::Create }
    }

    async fn preview(&self, context: &mut PreviewContext<'_>, index: usize) -> Result<(), AppError> {
        let data = &self.0;
        if data.ignore { return Ok(()); }
        if data.name.trim().is_empty() { return Err(procedure_error(index, "saved view name is required")); }
        if !matches!(data.view_type.as_str(), "database-table" | "kanban" | "calendar" | "planning") {
            return Err(procedure_error(index, "saved view type is not supported"));
        }
        if !data.config.is_object() {
            return Err(procedure_error(index, "saved view config must be a JSON object"));
        }

        let table_index = context.table_index(data.table_uuid, index, "saved view references a table that must be declared first")?;
        if context.table_action(table_index) == PreviewAction::Ignored {
            return Err(procedure_error(index, "saved view references an ignored table"));
        }

        let field_ids = referenced_field_ids(&data.config, index)?;
        for field_uuid in field_ids {
            let declared = context.preview.tables[table_index].fields.iter()
                .any(|field| field.original_field_uuid == field_uuid && field.action != PreviewAction::Ignored);
            if !declared {
                return Err(procedure_error(index, "saved view configuration references a field that is not declared on its table in this module"));
            }
        }
        Ok(())
    }

    async fn test(&self, context: &mut TestContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore {
            context.attempted_action = Some(PreviewAction::Ignored);
            return Ok(PreviewAction::Ignored);
        }
        let table_uuid = context.table_uuid(self.0.table_uuid, index)?;
        let config = remap_config(self.0.config.clone(), |id| context.field_uuid(id, index), index)?;
        context.attempted_action = Some(PreviewAction::Create);
        context.services.create_saved_view(
            table_uuid,
            self.0.view_type.clone(),
            self.0.name.clone(),
            config,
        ).await?;
        Ok(PreviewAction::Create)
    }

    async fn execute(&self, context: &mut ExecuteContext<'_>, index: usize) -> Result<PreviewAction, AppError> {
        if self.0.ignore { return Ok(PreviewAction::Ignored); }
        let table_uuid = context.table_uuid(self.0.table_uuid, index)?;
        let config = remap_config(self.0.config.clone(), |id| context.field_uuid(id, index), index)?;
        context.services.create_saved_view(
            table_uuid,
            self.0.view_type.clone(),
            self.0.name.clone(),
            config,
        ).await?;
        Ok(PreviewAction::Create)
    }
}

fn is_field_reference_key(key: &str) -> bool {
    key == "field_uuid" || key.ends_with("_field") || key.ends_with("_field_uuid")
}

fn referenced_field_ids(value: &Value, index: usize) -> Result<Vec<Uuid>, AppError> {
    let mut ids = Vec::new();
    fn visit(value: &Value, ids: &mut Vec<Uuid>, index: usize) -> Result<(), AppError> {
        match value {
            Value::Object(object) => {
                for (key, child) in object {
                    if is_field_reference_key(key) && !child.is_null() {
                        let raw = child.as_str().ok_or_else(|| procedure_error(index, "saved view field reference must be a UUID string"))?;
                        let uuid = Uuid::parse_str(raw).map_err(|_| procedure_error(index, "saved view contains an invalid field UUID"))?;
                        ids.push(uuid);
                    } else {
                        visit(child, ids, index)?;
                    }
                }
            }
            Value::Array(items) => for item in items { visit(item, ids, index)?; },
            _ => {}
        }
        Ok(())
    }
    visit(value, &mut ids, index)?;
    ids.sort();
    ids.dedup();
    Ok(ids)
}

fn remap_config<F>(mut config: Value, mut map_field: F, index: usize) -> Result<Value, AppError>
where
    F: FnMut(Uuid) -> Result<Uuid, AppError>,
{
    fn visit<F>(value: &mut Value, map_field: &mut F, index: usize) -> Result<(), AppError>
    where F: FnMut(Uuid) -> Result<Uuid, AppError> {
        match value {
            Value::Object(object) => {
                for (key, child) in object.iter_mut() {
                    if is_field_reference_key(key) && !child.is_null() {
                        let raw = child.as_str().ok_or_else(|| procedure_error(index, "saved view field reference must be a UUID string"))?;
                        let source = Uuid::parse_str(raw).map_err(|_| procedure_error(index, "saved view contains an invalid field UUID"))?;
                        *child = Value::String(map_field(source)?.to_string());
                    } else {
                        visit(child, map_field, index)?;
                    }
                }
            }
            Value::Array(items) => for item in items { visit(item, map_field, index)?; },
            _ => {}
        }
        Ok(())
    }
    visit(&mut config, &mut map_field, index)?;
    Ok(config)
}
