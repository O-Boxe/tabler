use std::str::FromStr;

use serde_json::{Map, Value};
use uuid::Uuid;

use crate::{
    constants::service::ConstantService,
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
    constants: ConstantService,
}

impl<R> RecordProjectionService<R>
where
    R: CustomTableRepository + Clone + Sync,
{
    pub fn new(
        repository: R,
        records: CustomTableRecordService<R>,
        constants: ConstantService,
    ) -> Self {
        Self { repository, records, constants }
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
                    let value = self.resolve_scalar_path(record, path, depth, role_filter.clone()).await?;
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

                let relation_identifier = first_relation_segment(relation_selector)?;
                let relation_field = resolve_field_identifier(&fields, &relation_identifier)
                    .ok_or_else(|| {
                        AppError::Validation(format!(
                            "relation field '{relation_identifier}' was not found on table {}",
                            record.table_uuid
                        ))
                    })?;
                let relation_name = relation_field.normalized_name.clone();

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
                let nested_configuration = strip_relation_prefix(relation_selector, &relation_identifier)?;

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

    fn resolve_scalar_path<'a>(
        &'a self,
        record: &'a crate::custom_tables::records::CustomTableRecordResponse,
        path: &'a str,
        depth: usize,
        role_filter: Option<Value>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, AppError>> + Send + 'a>> {
        Box::pin(async move {
            if depth > 16 {
                return Err(AppError::Validation(
                    "record projection exceeds the maximum relation depth".to_string(),
                ));
            }

            // Constant bindings are terminal selectors and do not accept field transformations.
            if let Some(identifier) = path.strip_prefix("bind:") {
                if identifier.contains('>') {
                    return Err(AppError::Validation("constant bindings do not support field transformations".to_string()));
                }
                return self.constants.resolve_binding(identifier).await;
            }

            let (field_path, transformation) = split_transformation(path)?;
            let (identifier, remainder) = field_path.split_once('.')
                .map(|(first, rest)| (first, Some(rest)))
                .unwrap_or((field_path, None));
            if identifier.is_empty() || remainder.is_some_and(str::is_empty) {
                return Err(AppError::Validation(format!("invalid field path '{path}'")));
            }

            let fields = self.repository.list_fields_by_table_uuid(record.table_uuid).await?;
            let field = resolve_field_identifier(&fields, identifier)
                .ok_or_else(|| AppError::Validation(format!(
                    "field '{identifier}' was not found on table {}", record.table_uuid
                )))?;
            let value = record.values.get(&field.normalized_name).cloned().unwrap_or(Value::Null);
            let field_type = FieldType::from_str(&field.r#type)
                .map_err(|error| AppError::Validation(error.to_string()))?;

            let Some(remainder) = remainder else {
                if let Some(expression) = transformation {
                    let allowed = field_type.supported_transformations();
                    let method = expression.split_once(':').map(|(name, _)| name).unwrap_or(expression).trim();
                    if !allowed.iter().any(|item| item.name == method) {
                        return Err(AppError::Validation(format!(
                            "transformation '{method}' is not supported for field type '{}'",
                            field.r#type
                        )));
                    }
                    return field_type.apply_transformation(value, expression).map_err(|error| AppError::Validation(error.to_string()));
                }
                return Ok(value);
            };

            if !matches!(field_type, FieldType::Relation | FieldType::RelationMultiple) {
                return Err(AppError::Validation(format!(
                    "field path '{path}' traverses non-relation field '{}'", field.name
                )));
            }

            let related_table_uuid = field.props.get("table_uuid")
                .and_then(Value::as_str)
                .and_then(|value| Uuid::parse_str(value).ok())
                .ok_or_else(|| AppError::Validation(format!(
                    "relation field '{}' has an invalid table_uuid", field.name
                )))?;

            match field_type {
                FieldType::Relation => {
                    let Some(id) = value.as_i64() else {
                        return Ok(Value::Null);
                    };
                    let related = self.records.get_record(
                        related_table_uuid, id.to_string(), role_filter.clone()
                    ).await?;
                    let nested_path = if let Some(expression) = transformation { format!("{remainder}>{expression}") } else { remainder.to_string() };
                    self.resolve_scalar_path(&related, &nested_path, depth + 1, role_filter).await
                }
                FieldType::RelationMultiple => {
                    let ids = value.as_array().cloned().unwrap_or_default();
                    let mut projected = Vec::with_capacity(ids.len());
                    for id in ids {
                        let id = id.as_i64().ok_or_else(|| AppError::Validation(format!(
                            "relation_multiple field '{}' contains an invalid record ID", field.name
                        )))?;
                        let related = self.records.get_record(
                            related_table_uuid, id.to_string(), role_filter.clone()
                        ).await?;
                        let nested_path = if let Some(expression) = transformation { format!("{remainder}>{expression}") } else { remainder.to_string() };
                        projected.push(self.resolve_scalar_path(&related, &nested_path, depth + 1, role_filter.clone()).await?);
                    }
                    Ok(Value::Array(projected))
                }
                _ => unreachable!(),
            }
        })
    }
}


fn split_transformation(path: &str) -> Result<(&str, Option<&str>), AppError> {
    let Some((field_path, expression)) = path.split_once('>') else { return Ok((path, None)); };
    if field_path.trim().is_empty() || expression.trim().is_empty() {
        return Err(AppError::Validation(format!("invalid projection transformation '{path}'")));
    }
    Ok((field_path.trim(), Some(expression.trim())))
}

fn resolve_field_identifier<'a>(
    fields: &'a [crate::entities::custom_table_fields::Model],
    identifier: &str,
) -> Option<&'a crate::entities::custom_table_fields::Model> {
    if let Ok(uuid) = Uuid::parse_str(identifier) {
        fields.iter().find(|field| field.uuid == uuid)
    } else {
        fields.iter().find(|field| field.normalized_name == identifier)
    }
}

fn first_relation_segment(configuration: &Value) -> Result<String, AppError> {
    fn find(value: &Value) -> Option<String> {
        match value {
            Value::String(path) if !path.starts_with("bind:") => path.split_once('.').map(|(first, _)| first.to_string()),
            Value::String(_) => None,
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
        Value::String(path) if path.starts_with("bind:") => Ok(Value::String(path.clone())),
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
