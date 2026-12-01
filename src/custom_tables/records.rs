use std::str::FromStr;

use sea_orm::{
    ConnectionTrait,
    DatabaseBackend,
    Statement,
};
use serde_json::Value;
use uuid::Uuid;

use crate::{
    custom_tables::{
        field_type::{validate_field_name, FieldFilterOperator, FieldType},
        field_types::resolve_field_definition,
        repository::CustomTableRepository,
    },
    entities::{custom_table_fields},
    error::AppError,
};

#[derive(Clone, Debug, Default)]
pub struct CustomTableRecordService<R> {
    repository: R,
}

impl<R> CustomTableRecordService<R>
where
    R: CustomTableRepository,
{
    pub fn new(repository: R) -> Self {
        Self { repository }
    }

    pub async fn list_records_by_table(
        &self,
        table_uuid: Uuid,
        filters: Option<Value>,
        offset: Option<u64>,
        limit: Option<u64>,
    ) -> Result<CustomTableRecordsResponse, AppError> {
        let table = self
            .repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or_else(|| AppError::Validation(format!("table {} not found", table_uuid)))?;

        let fields = self.repository.list_fields_by_table_uuid(table_uuid).await?;
        let safe_table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));

        let select_columns = fields
            .iter()
            .map(|field| {
                let column_name = sanitize_sql_identifier(&field.normalized_name);
                format!("{column_name}::text AS \"{column_name}\"")
            })
            .collect::<Vec<_>>();

        let where_clause = filters
            .map(|filter_expr| build_sql_filter_expression(&fields, &filter_expr))
            .transpose()?;

        let mut count_sql = format!("SELECT COUNT(*) AS total FROM {safe_table_name}");
        if let Some(where_clause) = &where_clause {
            count_sql.push_str(&format!(" WHERE {where_clause}"));
        }

        let count_row = self
            .repository
            .db()
            .query_one(Statement::from_string(DatabaseBackend::Postgres, count_sql))
            .await
            .map_err(AppError::from)?
            .ok_or_else(|| {
                AppError::Database(sea_orm::DbErr::Custom(
                    "COUNT(*) query returned no result".to_string(),
                ))
            })?;
        let total: i64 = count_row.try_get("", "total").map_err(AppError::from)?;

        let mut sql = format!(
            "SELECT {} FROM {safe_table_name}",
            select_columns.join(", ")
        );
        if let Some(where_clause) = where_clause {
            sql.push_str(&format!(" WHERE {where_clause}"));
        }
        sql.push_str(" ORDER BY id");
        if let Some(limit) = limit {
            sql.push_str(&format!(" LIMIT {limit}"));
        }
        if let Some(offset) = offset {
            sql.push_str(&format!(" OFFSET {offset}"));
        }

        let rows = self
            .repository
            .db()
            .query_all(Statement::from_string(DatabaseBackend::Postgres, sql))
            .await
            .map_err(AppError::from)?;

        let mut records = Vec::with_capacity(rows.len());
        for row in rows {
            let mut object = serde_json::Map::new();

            for field in &fields {
                let column_name = sanitize_sql_identifier(&field.normalized_name);
                let raw: Option<String> = row.try_get("", &column_name).map_err(AppError::from)?;
                let value = raw
                    .map(|raw| parse_sql_value_for_field(&field, &raw))
                    .unwrap_or(serde_json::Value::Null);

                object.insert(field.normalized_name.clone(), value);
            }

            let id = object.get("id").cloned().ok_or_else(|| {
                AppError::Database(sea_orm::DbErr::Custom(
                    "record query returned no id column".to_string(),
                ))
            })?;

            records.push(CustomTableRecordResponse {
                id,
                table_uuid,
                values: serde_json::Value::Object(object),
            });
        }

        Ok(CustomTableRecordsResponse { records, total })
    }

    pub async fn get_record(
        &self,
        table_uuid: Uuid,
        record_id: String,
    ) -> Result<CustomTableRecordResponse, AppError> {
        let table = self
            .repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or_else(|| AppError::Validation(format!("table {} not found", table_uuid)))?;

        let fields = self.repository.list_fields_by_table_uuid(table_uuid).await?;
        let safe_table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));
        let select_columns = fields
            .iter()
            .map(|field| {
                let column_name = sanitize_sql_identifier(&field.normalized_name);
                format!("{column_name}::text AS \"{column_name}\"")
            })
            .collect::<Vec<_>>();
        let id_field = find_id_field(&fields)?;
        let id_literal = record_id_sql_literal(id_field, &record_id)?;
        let sql = format!(
            "SELECT {} FROM {safe_table_name} WHERE id = {id_literal} LIMIT 1",
            select_columns.join(", "),
        );

        let rows = self
            .repository
            .db()
            .query_all(Statement::from_string(DatabaseBackend::Postgres, sql))
            .await
            .map_err(AppError::from)?;

        let row = rows
            .into_iter()
            .next()
            .ok_or_else(|| AppError::Validation(format!("record {} not found", record_id)))?;

        record_from_row(&fields, table_uuid, &row)
    }

    pub async fn create_record(
        &self,
        table_uuid: Uuid,
        payload: serde_json::Value,
    ) -> Result<CustomTableRecordResponse, AppError> {
        let table = self
            .repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or(AppError::Validation(format!("table {} not found", table_uuid)))?;

        let fields = self.repository.list_fields_by_table_uuid(table_uuid).await?;
        validate_record_against_fields(&payload, &fields, true)?;

        let table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));

        let mut payload_obj = payload
            .as_object()
            .cloned()
            .ok_or_else(|| AppError::Validation("record payload must be a JSON object".to_string()))?;

        let id_field = find_id_field(&fields)?;
        let id_field_type = FieldType::from_str(&id_field.r#type)
            .map_err(|err| AppError::Validation(err.to_string()))?;
        if id_field_type == FieldType::Id {
            payload_obj.remove("id");
        } else if id_field_type == FieldType::Uuid {
            let record_uuid = payload_obj
                .get("id")
                .and_then(serde_json::Value::as_str)
                .and_then(|value| Uuid::parse_str(value).ok())
                .unwrap_or_else(Uuid::new_v4);
            payload_obj.insert(
                "id".to_string(),
                serde_json::Value::String(record_uuid.to_string()),
            );
        } else {
            return Err(AppError::Validation(
                "the table id field must use the id or uuid field type".to_string(),
            ));
        }
        validate_record_against_fields(&serde_json::Value::Object(payload_obj.clone()), &fields, true)?;

        let mut column_names = Vec::new();
        let mut value_literals = Vec::new();

        for field in &fields {
            let field_type = FieldType::from_str(&field.r#type)
                .map_err(|err| AppError::Validation(err.to_string()))?;
            if field_type == FieldType::Id {
                continue;
            }

            let key = field.normalized_name.clone();
            let value = payload_obj
                .get(&key)
                .or_else(|| payload_obj.get(&field.name));

            let value = value.ok_or_else(|| {
                AppError::Validation(format!("missing required field '{}' for table record", field.name))
            })?;
            column_names.push(sanitize_sql_identifier(&key));
            value_literals.push(sql_literal_for_value(value)?);
        }

        let insert_sql = if column_names.is_empty() {
            format!("INSERT INTO {table_name} DEFAULT VALUES RETURNING id::text AS \"id\"")
        } else {
            format!(
                "INSERT INTO {table_name} ({}) VALUES ({}) RETURNING id::text AS \"id\"",
                column_names.join(", "),
                value_literals.join(", ")
            )
        };

        let inserted_row = self.repository
            .db()
            .query_one(Statement::from_string(DatabaseBackend::Postgres, insert_sql))
            .await
            .map_err(AppError::from)?
            .ok_or_else(|| {
                AppError::Database(sea_orm::DbErr::Custom(
                    "insert query returned no record id".to_string(),
                ))
            })?;
        let record_id: String = inserted_row.try_get("", "id").map_err(AppError::from)?;

        self.get_record(table_uuid, record_id).await
    }

    pub async fn update_record(
        &self,
        table_uuid: Uuid,
        record_id: String,
        payload: serde_json::Value,
    ) -> Result<CustomTableRecordResponse, AppError> {
        let table = self
            .repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or(AppError::Validation(format!("table {} not found", table_uuid)))?;

        let fields = self.repository.list_fields_by_table_uuid(table_uuid).await?;
        validate_record_against_fields(&payload, &fields, false)?;

        let table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));
        let mut assignments = Vec::new();
        let payload_obj = payload.as_object().ok_or_else(|| {
            AppError::Validation("record payload must be a JSON object".to_string())
        })?;

        for field in &fields {
            let field_type = FieldType::from_str(&field.r#type)
                .map_err(|err| AppError::Validation(err.to_string()))?;
            if field.normalized_name == "id" || field_type == FieldType::Id {
                continue;
            }

            let value = payload_obj
                .get(&field.normalized_name)
                .or_else(|| payload_obj.get(&field.name));

            if let Some(value) = value {
                let column = sanitize_sql_identifier(&field.normalized_name);
                assignments.push(format!("{column} = {}", sql_literal_for_value(value)?));
            }
        }

        if assignments.is_empty() {
            return self.get_record(table_uuid, record_id).await;
        }

        let set_clause = assignments.join(", ");
        let id_field = find_id_field(&fields)?;
        let id_literal = record_id_sql_literal(id_field, &record_id)?;
        let sql = format!(
            "UPDATE {table_name} SET {set_clause} WHERE id = {id_literal}"
        );

        self.repository
            .db()
            .execute(Statement::from_string(DatabaseBackend::Postgres, sql))
            .await
            .map_err(AppError::from)?;

        self.get_record(table_uuid, record_id).await
    }

    pub async fn delete_record(&self, table_uuid: Uuid, record_id: String) -> Result<(), AppError> {
        let table = self
            .repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or_else(|| AppError::Validation(format!("table {} not found", table_uuid)))?;

        let fields = self.repository.list_fields_by_table_uuid(table_uuid).await?;
        let id_field = find_id_field(&fields)?;
        let id_literal = record_id_sql_literal(id_field, &record_id)?;
        let safe_table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));
        let sql = format!("DELETE FROM {safe_table_name} WHERE id = {id_literal}");

        self.repository
            .db()
            .execute(Statement::from_string(DatabaseBackend::Postgres, sql))
            .await
            .map_err(AppError::from)?;

        Ok(())
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct CustomTableRecordResponse {
    pub id: Value,
    pub table_uuid: Uuid,
    pub values: serde_json::Value,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct CustomTableRecordsResponse {
    pub records: Vec<CustomTableRecordResponse>,
    pub total: i64,
}


fn normalize_filter_expression(filter: &Value) -> &Value {
    if let Some(inner) = filter.get("$filters") {
        return inner;
    }
    filter
}

fn build_sql_filter_expression(
    fields: &[custom_table_fields::Model],
    filter: &Value,
) -> Result<String, AppError> {
    let filter = normalize_filter_expression(filter);
    let object = filter.as_object().ok_or_else(|| {
        AppError::Validation("filter must be a JSON object".to_string())
    })?;

    if let Some(and_filters) = object.get("$and") {
        let filters = and_filters
            .as_array()
            .ok_or_else(|| AppError::Validation("$and must be an array".to_string()))?;
        let clauses = filters
            .iter()
            .map(|child| build_sql_filter_expression(fields, child))
            .collect::<Result<Vec<_>, _>>()?;
        return Ok(format!("({})", clauses.join(" AND ")));
    }

    if let Some(or_filters) = object.get("$or") {
        let filters = or_filters
            .as_array()
            .ok_or_else(|| AppError::Validation("$or must be an array".to_string()))?;
        let clauses = filters
            .iter()
            .map(|child| build_sql_filter_expression(fields, child))
            .collect::<Result<Vec<_>, _>>()?;
        return Ok(format!("({})", clauses.join(" OR ")));
    }

    if let Some(not_filter) = object.get("$not") {
        let clause = build_sql_filter_expression(fields, not_filter)?;
        return Ok(format!("NOT ({clause})"));
    }

    let mut clauses = Vec::new();

    for (field_key, raw_condition) in object {
        if field_key.starts_with('$') {
            continue;
        }

        let field_key = validate_field_name(field_key)
            .map_err(|err| AppError::Validation(err.to_string()))?;

        let field = fields.iter().find(|field| {
            field.uuid.to_string() == field_key
                || field.name == field_key
                || field.normalized_name == field_key
        }).ok_or_else(|| AppError::Validation(format!("field '{}' not found in table", field_key)))?;

        let field_type = FieldType::from_str(&field.r#type)
            .map_err(|err| AppError::Validation(err.to_string()))?;

        let definition = resolve_field_definition(field_type.as_str())
            .map_err(|err| AppError::Validation(err.to_string()))?;

        let clause = if raw_condition.is_object() {
            let operators = raw_condition.as_object().ok_or_else(|| {
                AppError::Validation(format!("filter for '{}' must be an object", field_key))
            })?;

            let sub_clauses = operators
                .iter()
                .map(|(operator_name, expected_value)| {
                    let normalized_operator = operator_name.strip_prefix('$').unwrap_or(operator_name);
                    let operator = FieldFilterOperator::from_str(normalized_operator)
                        .map_err(|err| AppError::Validation(err.to_string()))?;
                    definition
                        .build_sql_filter(&field.normalized_name, operator, expected_value)
                        .map_err(|err| AppError::Validation(err.to_string()))
                })
                .collect::<Result<Vec<_>, AppError>>()?;
            format!("({})", sub_clauses.join(" AND "))
        } else {
            definition
                .build_sql_filter(&field.normalized_name, FieldFilterOperator::Eq, raw_condition)
                .map_err(|err| AppError::Validation(err.to_string()))?
        };

        clauses.push(clause);
    }

    Ok(if clauses.is_empty() {
        "TRUE".to_string()
    } else {
        format!("({})", clauses.join(" AND "))
    })
}

fn validate_allowed_field_key(value: &str) -> Result<String, AppError> {
    validate_field_name(value)
        .map_err(|err| AppError::Validation(err.to_string()))
}

fn find_id_field(
    fields: &[custom_table_fields::Model],
) -> Result<&custom_table_fields::Model, AppError> {
    fields
        .iter()
        .find(|field| field.normalized_name == "id")
        .ok_or_else(|| AppError::Validation("table id field not found".to_string()))
}

fn record_id_sql_literal(
    id_field: &custom_table_fields::Model,
    record_id: &str,
) -> Result<String, AppError> {
    match FieldType::from_str(&id_field.r#type)
        .map_err(|err| AppError::Validation(err.to_string()))?
    {
        FieldType::Id => {
            let id = record_id
                .parse::<i64>()
                .ok()
                .filter(|id| *id > 0)
                .ok_or_else(|| AppError::Validation("record id must be a positive integer".to_string()))?;
            Ok(id.to_string())
        }
        FieldType::Uuid => {
            let id = Uuid::parse_str(record_id)
                .map_err(|_| AppError::Validation("record id must be a valid UUID".to_string()))?;
            Ok(format!("'{id}'"))
        }
        _ => Err(AppError::Validation(
            "the table id field must use the id or uuid field type".to_string(),
        )),
    }
}

fn parse_sql_value_for_field(field: &custom_table_fields::Model, raw: &str) -> Value {
    let field_type = FieldType::from_str(&field.r#type).unwrap_or(FieldType::Text);

    match field_type {
        FieldType::Boolean => raw
            .parse::<bool>()
            .map(serde_json::Value::Bool)
            .unwrap_or(serde_json::Value::Null),
        FieldType::Number | FieldType::Decimal => raw
            .parse::<f64>()
            .map(|value| {
                let number = if value.fract() == 0.0 && value >= i64::MIN as f64 && value <= i64::MAX as f64 {
                    serde_json::Number::from(value as i64)
                } else {
                    serde_json::Number::from_f64(value).unwrap_or(serde_json::Number::from(0))
                };
                serde_json::Value::Number(number)
            })
            .unwrap_or(serde_json::Value::Null),
        FieldType::Id => raw
            .parse::<i64>()
            .map(serde_json::Number::from)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        FieldType::Date | FieldType::DateTime | FieldType::Text | FieldType::Select
        | FieldType::Uuid | FieldType::Relation => Value::String(raw.to_string()),
        FieldType::MultiSelect | FieldType::Json => {
            serde_json::from_str(raw).unwrap_or(Value::Null)
        }
    }
}

fn escape_sql_string(value: &str) -> String {
    value.replace("'", "''")
}

fn sanitize_sql_identifier(value: &str) -> String {
    let cleaned = value
        .trim()
        .chars()
        .map(|ch| match ch {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '_' => ch,
            _ => '_',
        })
        .collect::<String>();

    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "value".to_string()
    } else {
        trimmed.to_string()
    }
}

fn sql_literal_for_value(value: &Value) -> Result<String, AppError> {
    match value {
        Value::Null => Ok("NULL".to_string()),
        Value::Bool(v) => Ok(v.to_string()),
        Value::Number(v) => Ok(v.to_string()),
        Value::String(v) => Ok(format!("'{}'", escape_sql_string(v))),
        Value::Array(values) => {
            let items = values
                .iter()
                .map(sql_literal_for_value)
                .collect::<Result<Vec<_>, _>>()?;
            Ok(format!("({})", items.join(", ")))
        }
        Value::Object(_) => Err(AppError::Validation(
            "JSON objects are not supported in filter literals".to_string(),
        )),
    }
}

fn validate_record_against_fields(
    payload: &serde_json::Value,
    fields: &[custom_table_fields::Model],
    require_all_fields: bool,
) -> Result<(), AppError> {
    let obj = payload.as_object().ok_or_else(|| {
        AppError::Validation("record payload must be a JSON object".to_string())
    })?;

    for field in fields {
        let name = field.normalized_name.clone();
        let field_type = FieldType::from_str(&field.r#type)
            .map_err(|err| AppError::Validation(err.to_string()))?;
        if field.normalized_name == "id" || field_type == FieldType::Id {
            continue;
        }

        let value = obj.get(&name).or_else(|| obj.get(&field.name));

        if let Some(value) = value {
            let props = field.props.clone();
            field_type
                .validate_value(value, &props)
                .map_err(|err| AppError::Validation(err.to_string()))?;
        } else if field.is_required && require_all_fields {
            return Err(AppError::Validation(format!(
                "missing required field '{}' for table record",
                field.name
            )));
        }
    }

    Ok(())
}

fn record_from_row(
    fields: &[custom_table_fields::Model],
    table_uuid: Uuid,
    row: &sea_orm::QueryResult,
) -> Result<CustomTableRecordResponse, AppError> {
    let mut object = serde_json::Map::new();

    for field in fields {
        let column_name = sanitize_sql_identifier(&field.normalized_name);
        let raw: Option<String> = row.try_get("", &column_name).map_err(AppError::from)?;
        let value = raw
            .map(|raw| parse_sql_value_for_field(&field, &raw))
            .unwrap_or(serde_json::Value::Null);

        object.insert(field.normalized_name.clone(), value);
    }

    let id = object.get("id").cloned().ok_or_else(|| {
        AppError::Database(sea_orm::DbErr::Custom(
            "record query returned no id column".to_string(),
        ))
    })?;

    Ok(CustomTableRecordResponse {
        id,
        table_uuid,
        values: serde_json::Value::Object(object),
    })
}
