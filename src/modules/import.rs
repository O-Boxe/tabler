use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::{
    custom_tables::{
        dto::{CreateCustomFieldRequest, CreateCustomTableRequest, CustomFieldResponse, CustomTableResponse},
        records::CustomTableRecordService,
        repository::CustomTableRepository,
        service::CustomTableService,
    },
    error::AppError,
    modules::import_repository::ModuleImportRepository,
};

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PreviewAction {
    Create,
    Update,
    Unchanged,
    Ignored,
}

#[derive(Clone, Debug, Serialize, Default)]
pub struct RecordPreviewCounts {
    pub create: u64,
    pub update: u64,
    pub unchanged: u64,
    pub ignored: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct FieldImportPreview {
    pub original_field_uuid: Uuid,
    pub target_field_uuid: Option<Uuid>,
    pub name: String,
    pub action: PreviewAction,
}

#[derive(Clone, Debug, Serialize)]
pub struct TableImportPreview {
    pub original_table_uuid: Uuid,
    pub target_table_uuid: Option<Uuid>,
    pub plural_name: String,
    pub action: PreviewAction,
    pub fields: Vec<FieldImportPreview>,
    pub records: RecordPreviewCounts,
}

#[derive(Clone, Debug, Serialize)]
pub struct ModuleImportPreview {
    pub module_uuid: Uuid,
    pub tables: Vec<TableImportPreview>,
}

#[derive(Clone, Debug, Deserialize)]
struct ImportProcedure {
    op: String,
    #[serde(default)]
    ignore: bool,
    data: Value,
}

#[derive(Clone)]
pub struct ModuleImportService<I, R> {
    import_repository: I,
    table_service: CustomTableService<R>,
    record_service: CustomTableRecordService<R>,
}

impl<I, R> ModuleImportService<I, R>
where
    I: ModuleImportRepository + Clone,
    R: CustomTableRepository + Clone,
{
    pub fn new(
        import_repository: I,
        table_service: CustomTableService<R>,
        record_service: CustomTableRecordService<R>,
    ) -> Self {
        Self { import_repository, table_service, record_service }
    }

    /// Analyzes a module procedure array without writing to the database.
    pub async fn preview_import(
        &self,
        module_uuid: Uuid,
        module_definition: &Value,
    ) -> Result<ModuleImportPreview, AppError> {
        let procedures: Vec<ImportProcedure> = serde_json::from_value(module_definition.clone())
            .map_err(|error| AppError::Validation(format!("invalid module procedure file: {error}")))?;

        let mut preview = ModuleImportPreview { module_uuid, tables: Vec::new() };
        let mut table_indexes: HashMap<Uuid, usize> = HashMap::new();
        let mut resolved_tables: HashMap<Uuid, Uuid> = HashMap::new();

        for (index, procedure) in procedures.into_iter().enumerate() {
            let ignored = procedure.ignore || procedure.data.get("ignore").and_then(Value::as_bool).unwrap_or(false);

            match procedure.op.as_str() {
                "create_custom_table" => {
                    let original_uuid = read_uuid_any(&procedure.data, &["uuid", "original_table_uuid", "table_uuid"], index)?;
                    let request: CreateCustomTableRequest = serde_json::from_value(strip_keys(
                        &procedure.data, &["uuid", "original_table_uuid", "table_uuid", "ignore"]
                    )).map_err(|error| procedure_error(index, error))?;
                    if request.plural_name.trim().is_empty() || request.singular_name.trim().is_empty() {
                        return Err(AppError::Validation(format!("procedure {} has an empty table name", index + 1)));
                    }

                    let mapped_uuid = self.import_repository
                        .find_table_mapping(module_uuid, original_uuid).await?;
                    let target = if let Some(table) = self.table_service.find_table_with_fields(original_uuid).await? {
                        Some(table)
                    } else if let Some(uuid) = mapped_uuid {
                        self.table_service.find_table_with_fields(uuid).await?
                    } else {
                        None
                    };

                    let (target_uuid, action) = if ignored {
                        (None, PreviewAction::Ignored)
                    } else { match target {
                        Some(table) => {
                            let action = if table_matches(&table, &request) {
                                PreviewAction::Unchanged
                            } else {
                                PreviewAction::Update
                            };
                            (Some(table.uuid), action)
                        }
                        None => (None, PreviewAction::Create),
                    }};

                    if let Some(uuid) = target_uuid {
                        resolved_tables.insert(original_uuid, uuid);
                    }
                    let item = TableImportPreview {
                        original_table_uuid: original_uuid,
                        target_table_uuid: target_uuid,
                        plural_name: request.plural_name.clone(),
                        action,
                        fields: Vec::new(),
                        records: RecordPreviewCounts::default(),
                    };
                    table_indexes.insert(original_uuid, preview.tables.len());
                    preview.tables.push(item);
                }
                "create_custom_table_field" => {
                    let original_field_uuid = read_uuid_any(&procedure.data, &["uuid", "original_field_uuid", "field_uuid"], index)?;
                    let original_table_uuid = read_uuid_any(&procedure.data, &["table_uuid", "original_table_uuid"], index)?;
                    let table_index = *table_indexes.get(&original_table_uuid).ok_or_else(|| {
                        AppError::Validation(format!(
                            "procedure {} references table {} before its create_custom_table procedure",
                            index + 1, original_table_uuid
                        ))
                    })?;
                    let request: CreateCustomFieldRequest = serde_json::from_value(strip_keys(
                        &procedure.data, &["uuid", "original_field_uuid", "field_uuid", "table_uuid", "ignore"]
                    )).map_err(|error| procedure_error(index, error))?;
                    if ignored || preview.tables[table_index].action == PreviewAction::Ignored {
                        preview.tables[table_index].fields.push(FieldImportPreview {
                            original_field_uuid,
                            target_field_uuid: None,
                            name: request.name,
                            action: PreviewAction::Ignored,
                        });
                        continue;
                    }
                    request.validate().map_err(|error| AppError::Validation(error.to_string()))?;

                    let mapped_uuid = self.import_repository
                        .find_field_mapping(module_uuid, original_field_uuid).await?;
                    let target_table_uuid = resolved_tables.get(&original_table_uuid).copied();
                    let existing = if let Some(uuid) = mapped_uuid {
                        self.table_service.find_field(uuid).await?
                    } else {
                        self.table_service.find_field(original_field_uuid).await?
                    };

                    let (target_uuid, action) = match existing {
                        Some(field) if target_table_uuid == Some(field.table_uuid) => {
                            let action = if field_matches(&field, &request) {
                                PreviewAction::Unchanged
                            } else {
                                PreviewAction::Update
                            };
                            (Some(field.uuid), action)
                        }
                        _ => (None, PreviewAction::Create),
                    };

                    preview.tables[table_index].fields.push(FieldImportPreview {
                        original_field_uuid,
                        target_field_uuid: target_uuid,
                        name: request.name,
                        action,
                    });
                }
                "create_custom_table_record" => {
                    let original_table_uuid = read_uuid_any(&procedure.data, &["table_uuid", "original_table_uuid"], index)?;
                    let table_index = *table_indexes.get(&original_table_uuid).ok_or_else(|| {
                        AppError::Validation(format!(
                            "procedure {} references table {} before its create_custom_table procedure",
                            index + 1, original_table_uuid
                        ))
                    })?;
                    if ignored || preview.tables[table_index].action == PreviewAction::Ignored {
                        preview.tables[table_index].records.ignored += 1;
                        continue;
                    }
                    let Some(target_table_uuid) = resolved_tables.get(&original_table_uuid).copied() else {
                        // Records for a table that would itself be created are new by definition.
                        preview.tables[table_index].records.create += 1;
                        continue;
                    };

                    let values = record_values(&procedure.data)?;
                    let record_id = values.get("id").map(value_to_record_id).transpose()?;
                    let existing = if let Some(record_id) = record_id {
                        self.record_service.find_record(target_table_uuid, &record_id).await?
                    } else {
                        None
                    };

                    match existing {
                        None => preview.tables[table_index].records.create += 1,
                        Some(record) => {
                            let incoming = without_id(&Value::Object(values.clone()));
                            let current = without_id(&record.values);
                            if incoming == current {
                                preview.tables[table_index].records.unchanged += 1;
                            } else {
                                preview.tables[table_index].records.update += 1;
                            }
                        }
                    }
                }
                operation => {
                    return Err(AppError::Validation(format!(
                        "procedure {} has unsupported operation '{}'", index + 1, operation
                    )));
                }
            }
        }

        Ok(preview)
    }

    pub async fn execute_import(
        &self,
        _module_uuid: Uuid,
        _module_definition: &Value,
    ) -> Result<Value, AppError> {
        Err(AppError::Validation("module import execution is not implemented yet".into()))
    }
}

fn read_uuid_any(data: &Value, keys: &[&str], index: usize) -> Result<Uuid, AppError> {
    for key in keys {
        if let Some(uuid) = data.get(*key).and_then(Value::as_str)
            .and_then(|value| Uuid::parse_str(value).ok())
        {
            return Ok(uuid);
        }
    }
    Err(AppError::Validation(format!(
        "procedure {} is missing a valid UUID (expected one of: {})",
        index + 1,
        keys.join(", ")
    )))
}

fn strip_keys(data: &Value, keys: &[&str]) -> Value {
    let mut object = data.as_object().cloned().unwrap_or_default();
    for key in keys { object.remove(*key); }
    Value::Object(object)
}

fn procedure_error(index: usize, error: serde_json::Error) -> AppError {
    AppError::Validation(format!("invalid data in procedure {}: {error}", index + 1))
}

fn table_matches(existing: &CustomTableResponse, incoming: &CreateCustomTableRequest) -> bool {
    existing.plural_name == incoming.plural_name.trim()
        && existing.singular_name == incoming.singular_name.trim()
        && existing.symbol == incoming.symbol.trim()
}

fn field_matches(existing: &CustomFieldResponse, incoming: &CreateCustomFieldRequest) -> bool {
    existing.name == incoming.name.trim()
        && incoming.normalized_name.as_ref().is_none_or(|name| existing.normalized_name == *name)
        && existing.field_type == incoming.field_type.as_str()
        && existing.is_unique == incoming.is_unique.unwrap_or(false)
        && existing.is_required == incoming.is_required.unwrap_or(false)
        && existing.props == incoming.props.clone().unwrap_or_else(|| serde_json::json!({}))
}

fn record_values(data: &Value) -> Result<&Map<String, Value>, AppError> {
    data.get("values").and_then(Value::as_object)
        .or_else(|| data.as_object())
        .ok_or_else(|| AppError::Validation("record data must be a JSON object".into()))
}

fn value_to_record_id(value: &Value) -> Result<String, AppError> {
    match value {
        Value::String(value) => Ok(value.clone()),
        Value::Number(value) => Ok(value.to_string()),
        _ => Err(AppError::Validation("record id must be a string or number".into())),
    }
}

fn without_id(value: &Value) -> Value {
    let mut object = value.as_object().cloned().unwrap_or_default();
    object.remove("id");
    object.remove("table_uuid");
    object.remove("original_table_uuid");
    object.remove("original_field_uuid");
    object.remove("field_uuid");
    object.remove("ignore");
    Value::Object(object)
}
