use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use sea_orm::{ConnectionTrait, DatabaseBackend, Statement};
use serde::{Deserialize, Serialize};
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

#[derive(Clone, Debug, Deserialize)]
pub struct ImportRequest {
    pub csv_content: String,
    /// CSV header -> custom field UUID.
    pub bindings: HashMap<String, Uuid>,
    pub delimiter: Option<char>,
    /// Optional unique field used to match existing records for updates.
    #[serde(default)]
    pub match_field: Option<Uuid>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ImportFieldError {
    pub field_uuid: Option<Uuid>,
    pub field_name: Option<String>,
    pub message: String,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ImportOperation {
    Create,
    Update,
}

#[derive(Clone, Debug, Serialize)]
pub struct ImportPreviewRow {
    pub row_number: usize,
    pub valid: bool,
    pub operation: ImportOperation,
    pub record_id: Option<Value>,
    pub values: Value,
    pub errors: Vec<ImportFieldError>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ImportPreview {
    pub table_uuid: Uuid,
    pub total_rows: usize,
    pub valid_rows: usize,
    pub invalid_rows: usize,
    pub rows: Vec<ImportPreviewRow>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ImportExecutionResult {
    pub table_uuid: Uuid,
    pub total_rows: usize,
    pub imported_rows: usize,
    pub failed_rows: usize,
    pub rows: Vec<ImportExecutionRow>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ImportExecutionRow {
    pub row_number: usize,
    pub success: bool,
    pub record_id: Option<Value>,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct ImportService<R> {
    repository: R,
    record_service: CustomTableRecordService<R>,
}

impl<R> ImportService<R>
where
    R: CustomTableRepository + Clone,
{
    pub fn new(repository: R, record_service: CustomTableRecordService<R>) -> Self {
        Self { repository, record_service }
    }

    pub async fn preview(&self, table_uuid: Uuid, request: &ImportRequest) -> Result<ImportPreview, AppError> {
        let table = self.repository.find_table_by_uuid(table_uuid).await?
            .ok_or_else(|| AppError::Validation(format!("table {} not found", table_uuid)))?;
        let fields = self.repository.list_fields_by_table_uuid(table_uuid).await?;
        let delimiter = request.delimiter.map(|value| value as u8)
            .unwrap_or_else(|| detect_delimiter(&request.csv_content));

        let mut reader = csv::ReaderBuilder::new()
            .delimiter(delimiter)
            .trim(csv::Trim::All)
            .flexible(false)
            .from_reader(request.csv_content.trim_start_matches('\u{feff}').as_bytes());

        let headers = reader.headers()
            .map_err(|error| AppError::Validation(format!("invalid CSV header: {error}")))?
            .clone();
        if headers.is_empty() {
            return Err(AppError::Validation("CSV file has no columns".to_string()));
        }

        let mut bound_fields = HashMap::new();
        let mut mapped_fields = HashSet::new();

        for (header, field_uuid) in &request.bindings {
            if !headers.iter().any(|candidate| candidate == header) {
                return Err(AppError::Validation(format!("CSV column '{}' does not exist", header)));
            }
            let field = fields.iter().find(|field| field.uuid == *field_uuid)
                .ok_or_else(|| AppError::Validation(format!("field {} does not belong to this table", field_uuid)))?;
            if !mapped_fields.insert(*field_uuid) {
                return Err(AppError::Validation(format!("field '{}' is bound to multiple CSV columns", field.name)));
            }
            let field_type = FieldType::from_str(&field.r#type)
                .map_err(|error| AppError::Validation(error.to_string()))?;
            if matches!(field_type, FieldType::CreatedAt | FieldType::UpdatedAt | FieldType::Calculation) {
                return Err(AppError::Validation(format!("field '{}' is managed by Tabler and cannot be imported", field.name)));
            }
            bound_fields.insert(header.clone(), field);
        }

        if let Some(match_field_uuid) = request.match_field {
            let match_field = fields.iter().find(|field| field.uuid == match_field_uuid)
                .ok_or_else(|| AppError::Validation(format!("match field {} does not belong to this table", match_field_uuid)))?;
            if !match_field.is_unique {
                return Err(AppError::Validation(format!("field '{}' must be unique to be used as an import identifier", match_field.name)));
            }
            if !mapped_fields.contains(&match_field_uuid) {
                return Err(AppError::Validation(format!("identifier field '{}' must be bound to a CSV column", match_field.name)));
            }
        }

        let missing_required: Vec<String> = fields.iter()
            .filter(|field| field.is_required)
            .filter(|field| {
                let kind = FieldType::from_str(&field.r#type).ok();
                !matches!(kind, Some(FieldType::Id | FieldType::CreatedAt | FieldType::UpdatedAt | FieldType::Calculation))
                    && !mapped_fields.contains(&field.uuid)
            })
            .map(|field| field.name.clone())
            .collect();
        if !missing_required.is_empty() {
            return Err(AppError::Validation(format!(
                "required fields must be bound before preview: {}", missing_required.join(", ")
            )));
        }

        let mut rows = Vec::new();
        let mut seen_unique: HashMap<Uuid, HashMap<String, usize>> = HashMap::new();

        for (index, csv_row) in reader.records().enumerate() {
            let row_number = index + 2;
            let csv_row = csv_row.map_err(|error| AppError::Validation(format!("CSV row {}: {}", row_number, error)))?;
            let mut values = Map::new();
            let mut errors = Vec::new();

            for (column_index, header) in headers.iter().enumerate() {
                let Some(field) = bound_fields.get(header) else { continue };
                let raw = csv_row.get(column_index).unwrap_or_default().trim();
                if raw.is_empty() {
                    if field.is_required {
                        errors.push(field_error(field.uuid, &field.name, "required value is empty"));
                    }
                    continue;
                }

                let field_type = FieldType::from_str(&field.r#type)
                    .map_err(|error| AppError::Validation(error.to_string()))?;
                match field_type.parse_import_value(raw, &field.props) {
                    Ok(value) => {
                        if let Err(error) = field_type.validate_value(&value, &field.props) {
                            errors.push(field_error(field.uuid, &field.name, &error.to_string()));
                            continue;
                        }

                        if matches!(field_type, FieldType::Relation | FieldType::RelationMultiple) {
                            if let Err(message) = self.validate_relation_value(field, field_type, &value).await {
                                errors.push(field_error(field.uuid, &field.name, &message));
                                continue;
                            }
                        }

                        if field.is_unique {
                            let key = value.to_string();
                            let seen = seen_unique.entry(field.uuid).or_default();
                            if let Some(previous) = seen.get(&key) {
                                errors.push(field_error(field.uuid, &field.name,
                                    &format!("duplicate value in CSV (already present on row {})", previous)));
                            } else {
                                seen.insert(key, row_number);
                            }
                        }
                        values.insert(field.normalized_name.clone(), value);
                    }
                    Err(error) => errors.push(field_error(field.uuid, &field.name, &error.to_string())),
                }
            }

            let record_id = if let Some(match_field_uuid) = request.match_field {
                let match_field = fields.iter().find(|field| field.uuid == match_field_uuid)
                    .expect("validated match field must exist");
                match values.get(&match_field.normalized_name) {
                    Some(value) => self.find_record_id_by_value(&table.slug, &match_field.normalized_name, value).await?,
                    None => {
                        errors.push(field_error(
                            match_field.uuid,
                            &match_field.name,
                            "identifier value is required when update matching is enabled",
                        ));
                        None
                    }
                }
            } else {
                None
            };

            // Check unique constraints after resolving the match target so an update
            // may keep its own existing unique values.
            for field in fields.iter().filter(|field| field.is_unique) {
                if request.match_field == Some(field.uuid) { continue; }
                let Some(value) = values.get(&field.normalized_name) else { continue };
                if self.value_exists_except_id(&table.slug, &field.normalized_name, value, record_id.as_ref()).await? {
                    errors.push(field_error(field.uuid, &field.name, "value already exists in this table"));
                }
            }

            let operation = if record_id.is_some() { ImportOperation::Update } else { ImportOperation::Create };
            rows.push(ImportPreviewRow {
                row_number,
                valid: errors.is_empty(),
                operation,
                record_id,
                values: Value::Object(values),
                errors,
            });
        }

        let valid_rows = rows.iter().filter(|row| row.valid).count();
        let total_rows = rows.len();
        Ok(ImportPreview { table_uuid, total_rows, valid_rows, invalid_rows: total_rows - valid_rows, rows })
    }

    pub async fn execute(
        &self,
        table_uuid: Uuid,
        request: &ImportRequest,
        create_role_filter: Option<Value>,
        update_role_filter: Option<Value>,
    ) -> Result<ImportExecutionResult, AppError> {
        // Revalidate at execution time; the preview is advisory and can become stale.
        let preview = self.preview(table_uuid, request).await?;
        let mut results = Vec::with_capacity(preview.rows.len());

        for row in preview.rows {
            if !row.valid {
                let message = row.errors.iter().map(|error| match (&error.field_name, &error.message) {
                    (Some(name), message) => format!("{}: {}", name, message),
                    (_, message) => message.clone(),
                }).collect::<Vec<_>>().join("; ");
                results.push(ImportExecutionRow { row_number: row.row_number, success: false, record_id: None, error: Some(message) });
                continue;
            }

            let result = if let Some(record_id) = row.record_id {
                self.record_service.update_record_with_filter(
                    table_uuid,
                    record_id.to_string(),
                    row.values,
                    update_role_filter.clone(),
                ).await
            } else {
                self.record_service.create_record_with_filter(table_uuid, row.values, create_role_filter.clone()).await
            };
            match result {
                Ok(record) => results.push(ImportExecutionRow { row_number: row.row_number, success: true, record_id: Some(record.id), error: None }),
                Err(error) => results.push(ImportExecutionRow { row_number: row.row_number, success: false, record_id: None, error: Some(error.to_string()) }),
            }
        }

        let imported_rows = results.iter().filter(|row| row.success).count();
        let total_rows = results.len();
        Ok(ImportExecutionResult { table_uuid, total_rows, imported_rows, failed_rows: total_rows - imported_rows, rows: results })
    }

    async fn validate_relation_value(
        &self,
        field: &crate::entities::custom_table_fields::Model,
        field_type: FieldType,
        value: &Value,
    ) -> Result<(), String> {
        let table_uuid = field.props.get("table_uuid")
            .and_then(Value::as_str)
            .ok_or_else(|| "relation field has no target table configured".to_string())?;
        let table_uuid = Uuid::parse_str(table_uuid)
            .map_err(|_| "relation field has an invalid target table UUID".to_string())?;
        let related_table = self.repository.find_table_by_uuid(table_uuid).await
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "related table does not exist".to_string())?;
        let ids: Vec<&Value> = match field_type {
            FieldType::Relation => vec![value],
            FieldType::RelationMultiple => value.as_array()
                .ok_or_else(|| "relation_multiple expects a JSON array of record IDs".to_string())?
                .iter().collect(),
            _ => return Ok(()),
        };

        let table_name = safe_identifier(&format!("custom_table_{}", related_table.slug))
            .map_err(|error| error.to_string())?;
        for id in ids {
            let id = id.as_i64().ok_or_else(|| "related record IDs must be integers".to_string())?;
            let sql = format!("SELECT EXISTS (SELECT 1 FROM {} WHERE id = {}) AS present", table_name, id);
            let row = self.repository.db().query_one(Statement::from_string(DatabaseBackend::Postgres, sql))
                .await.map_err(|error| error.to_string())?
                .ok_or_else(|| "related record lookup returned no row".to_string())?;
            let exists: bool = row.try_get("", "present").map_err(|error| error.to_string())?;
            if !exists {
                return Err(format!("related record {} does not exist", id));
            }
        }
        Ok(())
    }

    async fn find_record_id_by_value(&self, table_slug: &str, column: &str, value: &Value) -> Result<Option<Value>, AppError> {
        let table_name = safe_identifier(&format!("custom_table_{}", table_slug))?;
        let column_name = safe_identifier(column)?;
        let sql = format!(
            "SELECT id::text AS record_id FROM {} WHERE {}::text = ({}::text) ORDER BY id::BIGINT LIMIT 1",
            table_name, column_name, sql_literal(value)
        );
        let Some(row) = self.repository.db().query_one(Statement::from_string(DatabaseBackend::Postgres, sql))
            .await.map_err(AppError::from)? else { return Ok(None) };
        let id: String = row.try_get("", "record_id").map_err(AppError::from)?;
        let id = id.parse::<i64>().map(Value::from).unwrap_or(Value::String(id));
        Ok(Some(id))
    }

    async fn value_exists_except_id(&self, table_slug: &str, column: &str, value: &Value, excluded_id: Option<&Value>) -> Result<bool, AppError> {
        let table_name = safe_identifier(&format!("custom_table_{}", table_slug))?;
        let column_name = safe_identifier(column)?;
        let exclusion = excluded_id.map(|id| format!(" AND id::text <> {}", sql_literal(id))).unwrap_or_default();
        let sql = format!(
            "SELECT EXISTS (SELECT 1 FROM {} WHERE {}::text = ({}::text){}) AS present",
            table_name, column_name, sql_literal(value), exclusion
        );
        let row = self.repository.db().query_one(Statement::from_string(DatabaseBackend::Postgres, sql))
            .await.map_err(AppError::from)?
            .ok_or_else(|| AppError::Database(sea_orm::DbErr::Custom("unique-value lookup returned no row".to_string())))?;
        row.try_get("", "present").map_err(AppError::from)
    }
}

fn detect_delimiter(content: &str) -> u8 {
    let first_line = content.lines().next().unwrap_or_default();
    if first_line.matches(';').count() >= first_line.matches(',').count() { b';' } else { b',' }
}

fn field_error(field_uuid: Uuid, field_name: &str, message: &str) -> ImportFieldError {
    ImportFieldError { field_uuid: Some(field_uuid), field_name: Some(field_name.to_string()), message: message.to_string() }
}

fn safe_identifier(value: &str) -> Result<String, AppError> {
    if value.is_empty() || !value.chars().all(|character| character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_') {
        return Err(AppError::Validation(format!("unsafe SQL identifier '{}'", value)));
    }
    Ok(format!("\"{}\"", value))
}

fn sql_literal(value: &Value) -> String {
    match value {
        Value::Null => "NULL".to_string(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => format!("'{}'", value.replace('\'', "''")),
        other => format!("'{}'", other.to_string().replace('\'', "''")),
    }
}
