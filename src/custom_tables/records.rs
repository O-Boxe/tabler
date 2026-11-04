use std::{collections::BTreeMap, str::FromStr};

use chrono::Utc;
use sea_orm::{
    sea_query::Expr,
    ActiveModelTrait,
    ColumnTrait,
    EntityTrait,
    QueryFilter,
    Set,
};
use serde_json::Value;
use uuid::Uuid;

use crate::{
    custom_tables::{
        field_type::{validate_field_name, FieldFilterOperator, FieldType},
        field_types::resolve_field_definition,
        repository::CustomTableRepository,
    },
    entities::{custom_table_fields, custom_table_records},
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
    ) -> Result<Vec<CustomTableRecordResponse>, AppError> {
        let fields = self.repository.list_fields_by_table_uuid(table_uuid).await?;

        let mut query = custom_table_records::Entity::find()
            .filter(custom_table_records::Column::TableUuid.eq(table_uuid));

        if let Some(filter_expr) = filters {
            let sql = build_sql_filter_expression(&fields, &filter_expr)?;
            query = query.filter(Expr::cust(sql.as_str()));
        }

        let records = query.all(self.repository.db()).await.map_err(AppError::from)?;
        Ok(records.into_iter().map(CustomTableRecordResponse::from).collect())
    }

    pub async fn get_record(&self, record_uuid: Uuid) -> Result<CustomTableRecordResponse, AppError> {
        let record = custom_table_records::Entity::find_by_id(record_uuid)
            .one(self.repository.db())
            .await
            .map_err(AppError::from)?
            .ok_or_else(|| AppError::Validation(format!("record {} not found", record_uuid)))?;

        Ok(record.into())
    }

    pub async fn create_record(
        &self,
        table_uuid: Uuid,
        payload: serde_json::Value,
    ) -> Result<CustomTableRecordResponse, AppError> {
        let _table = self
            .repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or(AppError::Validation(format!("table {} not found", table_uuid)))?;

        let fields = self.repository.list_fields_by_table_uuid(table_uuid).await?;
        validate_record_against_fields(&payload, &fields)?;

        let mut map = std::collections::BTreeMap::new();
        if let Value::Object(obj) = &payload {
            for (key, value) in obj {
                map.insert(key.clone(), value.clone());
            }
        }

        let record = custom_table_records::ActiveModel {
            uuid: Set(Uuid::new_v4()),
            table_uuid: Set(table_uuid),
            values: Set(serde_json::Value::Object(serde_json::Map::from_iter(map.into_iter()))),
            created_at: Set(Utc::now().fixed_offset()),
            updated_at: Set(Utc::now().fixed_offset()),
        };

        let saved = record.insert(self.repository.db()).await?;

        Ok(CustomTableRecordResponse::from(saved))
    }

    pub async fn update_record(
        &self,
        record_uuid: Uuid,
        payload: serde_json::Value,
    ) -> Result<CustomTableRecordResponse, AppError> {
        let record = custom_table_records::Entity::find_by_id(record_uuid)
            .one(self.repository.db())
            .await
            .map_err(AppError::from)?
            .ok_or_else(|| AppError::Validation(format!("record {} not found", record_uuid)))?;

        let fields = self.repository.list_fields_by_table_uuid(record.table_uuid).await?;
        validate_record_against_fields(&payload, &fields)?;

        let mut active: custom_table_records::ActiveModel = record.into();
        active.values = Set(payload.clone());
        active.updated_at = Set(Utc::now().fixed_offset());

        let saved = active.update(self.repository.db()).await?;
        Ok(CustomTableRecordResponse::from(saved))
    }

    pub async fn delete_record(&self, record_uuid: Uuid) -> Result<(), AppError> {
        let record = custom_table_records::Entity::find_by_id(record_uuid)
            .one(self.repository.db())
            .await
            .map_err(AppError::from)?
            .ok_or_else(|| AppError::Validation(format!("record {} not found", record_uuid)))?;

        let _ = record;
        custom_table_records::Entity::delete_by_id(record_uuid)
            .exec(self.repository.db())
            .await
            .map_err(AppError::from)?;

        Ok(())
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct CustomTableRecordResponse {
    pub uuid: Uuid,
    pub table_uuid: Uuid,
    pub values: serde_json::Value,
    pub created_at: chrono::DateTime<chrono::FixedOffset>,
    pub updated_at: chrono::DateTime<chrono::FixedOffset>,
}

impl From<custom_table_records::Model> for CustomTableRecordResponse {
    fn from(value: custom_table_records::Model) -> Self {
        Self {
            uuid: value.uuid,
            table_uuid: value.table_uuid,
            values: value.values,
            created_at: value.created_at,
            updated_at: value.updated_at,
        }
    }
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
                    let operator = FieldFilterOperator::from_str(operator_name)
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

fn jsonb_field_expr(field_name: &str) -> Result<String, AppError> {
    let field_name = validate_allowed_field_key(field_name)?;
    Ok(format!("values ->> '{}'", escape_sql_string(&field_name)))
}

fn escape_sql_string(value: &str) -> String {
    value.replace("'", "''")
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
) -> Result<(), AppError> {
    let obj = payload.as_object().ok_or_else(|| {
        AppError::Validation("record payload must be a JSON object".to_string())
    })?;

    for field in fields {
        let name = field.normalized_name.clone();
        let field_type = FieldType::from_str(&field.r#type)
            .map_err(|err| AppError::Validation(err.to_string()))?;

        let value = obj.get(&name).or_else(|| obj.get(&field.name));

        if let Some(value) = value {
            let props = field.props.clone();
            field_type
                .validate_value(value, &props)
                .map_err(|err| AppError::Validation(err.to_string()))?;
        } else if field.is_required {
            return Err(AppError::Validation(format!(
                "missing required field '{}' for table record",
                field.name
            )));
        }
    }

    Ok(())
}
