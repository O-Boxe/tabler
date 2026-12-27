use std::str::FromStr;

use serde_json::{Map, Value};
use uuid::Uuid;

use crate::{
    custom_tables::{
        field_type::FieldType,
        records::CustomTableRecordService,
        repository::CustomTableRepository,
    },
    error::AppError,
};

/// Builds a JSON object from a custom-table record using a caller-provided projection.
///
/// String values in the configuration are field paths. Object values describe
/// relations and may be nested to any depth:
///
/// {
///   "firstname": "firstname",
///   "clients": { "name": "client.name" }
/// }
#[derive(Clone)]
pub struct RecordProjectionService<R> {
    repository: R,
    records: CustomTableRecordService<R>,
}

impl<R> RecordProjectionService<R>
where
    R: CustomTableRepository + Clone + Sync,
{
    pub fn new(repository: R, records: CustomTableRecordService<R>) -> Self {
        Self { repository, records }
    }

    pub async fn project(
        &self,
        table_uuid: Uuid,
        record_id: impl Into<String>,
        configuration: Value,
        role_filter:Option<Value>,
    ) -> Result<Value, AppError> {
        let record = self.records.get_record(table_uuid, record_id.into(), role_filter.clone()).await?;
        self.project_record(&record, &configuration, 0, role_filter).await
    }

    fn project_record<'a>(
        &'a self,
        record: &'a crate::custom_tables::records::CustomTableRecordResponse,
        configuration: &'a Value,
        depth: usize,
        role_filter:Option<Value>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, AppError>> + Send + 'a>> {
        Box::pin(async move {
            if depth > 16 {
                return Err(AppError::Validation(
                    "record projection exceeds the maximum relation depth".to_string(),
                ));
            }

            let config = configuration.as_object().ok_or_else(|| {
                AppError::Validation("record projection must be a JSON object".to_string())
            })?;

            let fields = self.repository.list_fields_by_table_uuid(record.table_uuid).await?;
            let mut output = Map::with_capacity(config.len());

            for (output_key, selector) in config {
                if let Some(path) = selector.as_str() {
                    let value = self.resolve_scalar_path(&record.values, &fields, path)?;
                    output.insert(output_key.clone(), value);
                    continue;
                }

                // An array containing one projection object forces the relation
                // result to be represented as an array, even for a single relation.
                let force_array = selector.is_array();
                let relation_selector = if let Some(items) = selector.as_array() {
                    if items.len() != 1 {
                        return Err(AppError::Validation(format!(
                            "array projection entry '{output_key}' must contain exactly one object"
                        )));
                    }
                    &items[0]
                } else {
                    selector
                };

                relation_selector.as_object().ok_or_else(|| {
                    AppError::Validation(format!(
                        "projection entry '{output_key}' must be a field path, an object, or an array containing one object"
                    ))
                })?;

                let relation_name = first_relation_segment(relation_selector)?;
                let relation_field = fields
                    .iter()
                    .find(|field| field.normalized_name == relation_name)
                    .ok_or_else(|| {
                        AppError::Validation(format!(
                            "relation field '{relation_name}' was not found on table {}",
                            record.table_uuid
                        ))
                    })?;

                let relation_type = FieldType::from_str(&relation_field.r#type)
                    .map_err(|error| AppError::Validation(error.to_string()))?;

                let related_table_uuid = relation_field
                    .props
                    .get("table_uuid")
                    .and_then(Value::as_str)
                    .and_then(|value| Uuid::parse_str(value).ok())
                    .ok_or_else(|| {
                        AppError::Validation(format!(
                            "relation field '{}' has an invalid table_uuid",
                            relation_field.name
                        ))
                    })?;

                let relation_value = record.values.get(&relation_name).unwrap_or(&Value::Null);
                let nested_configuration = strip_relation_prefix(relation_selector, &relation_name)?;

                match relation_type {
                    FieldType::Relation => {
                        let Some(id) = relation_value.as_i64() else {
                            output.insert(
                                output_key.clone(),
                                if force_array {
                                    Value::Array(Vec::new())
                                } else {
                                    Value::Null
                                },
                            );
                            continue;
                        };

                        let related = self
                            .records
                            .get_record(related_table_uuid, id.to_string(), role_filter.clone())
                            .await?;
                        let projected = self
                            .project_record(&related, &nested_configuration, depth + 1, role_filter.clone())
                            .await?;
                        output.insert(
                            output_key.clone(),
                            if force_array {
                                Value::Array(vec![projected])
                            } else {
                                projected
                            },
                        );
                    }
                    FieldType::RelationMultiple => {
                        let ids = relation_value.as_array().cloned().unwrap_or_default();

                        let mut projected_records = Vec::with_capacity(ids.len());
                        for id in &ids {
                            let id = id.as_i64().ok_or_else(|| {
                                AppError::Validation(format!(
                                    "relation_multiple field '{}' contains an invalid record ID",
                                    relation_field.name
                                ))
                            })?;
                            let related = self
                                .records
                                .get_record(related_table_uuid, id.to_string(), role_filter.clone())
                                .await?;
                            projected_records.push(
                                self.project_record(&related, &nested_configuration, depth + 1, role_filter.clone())
                                    .await?,
                            );
                        }
                        output.insert(output_key.clone(), Value::Array(projected_records));
                    }
                    _ => {
                        return Err(AppError::Validation(format!(
                            "field '{}' is not a relation",
                            relation_field.name
                        )));
                    }
                }
            }

            Ok(Value::Object(output))
        })
    }

    fn resolve_scalar_path(
        &self,
        values: &Value,
        fields: &[crate::entities::custom_table_fields::Model],
        path: &str,
    ) -> Result<Value, AppError> {
        let mut segments = path.split('.');
        let first = segments.next().unwrap_or_default();
        let field = fields
            .iter()
            .find(|field| field.normalized_name == first)
            .ok_or_else(|| AppError::Validation(format!("field '{first}' was not found")))?;

        if segments.next().is_some() {
            return Err(AppError::Validation(format!(
                "field path '{path}' traverses a relation; use a nested projection object"
            )));
        }

        Ok(values.get(&field.normalized_name).cloned().unwrap_or(Value::Null))
    }
}

fn first_relation_segment(configuration: &Value) -> Result<String, AppError> {
    fn find(value: &Value) -> Option<String> {
        match value {
            Value::String(path) => path.split_once('.').map(|(first, _)| first.to_string()),
            Value::Object(object) => object.values().find_map(find),
            _ => None,
        }
    }

    find(configuration).ok_or_else(|| {
        AppError::Validation(
            "nested projection must contain a dotted relation field path".to_string(),
        )
    })
}

fn strip_relation_prefix(configuration: &Value, prefix: &str) -> Result<Value, AppError> {
    match configuration {
        Value::String(path) => {
            let (relation, remainder) = path.split_once('.').ok_or_else(|| {
                AppError::Validation(format!(
                    "nested field path '{path}' must start with '{prefix}.'"
                ))
            })?;

            if relation != prefix || remainder.is_empty() {
                return Err(AppError::Validation(format!(
                    "nested field path '{path}' must start with '{prefix}.'"
                )));
            }

            Ok(Value::String(remainder.to_string()))
        }
        Value::Object(object) => {
            let mut result = Map::with_capacity(object.len());
            for (key, value) in object {
                result.insert(key.clone(), strip_relation_prefix(value, prefix)?);
            }
            Ok(Value::Object(result))
        }
        _ => Err(AppError::Validation(
            "nested projection entries must be strings or objects".to_string(),
        )),
    }
}
