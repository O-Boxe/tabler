use serde_json::Value;
use crate::{custom_tables::field_type::FieldType, entities::custom_table_fields, error::AppError};

pub mod calendar;
pub mod database_table;
pub mod kanban;
pub mod planning;

pub fn validate_view_config(
    view_type: &str,
    config: &Value,
    fields: &[custom_table_fields::Model],
) -> Result<(), AppError> {
    match view_type {
        "database-table" => database_table::validate_props(config, fields),
        "kanban" => kanban::validate_props(config, fields),
        "calendar" => calendar::validate_props(config, fields),
        "planning" => planning::validate_props(config, fields),
        _ => Err(AppError::Validation(format!("unsupported custom table view type '{view_type}'"))),
    }
}

pub(super) fn validate_object(config: &Value, view_type: &str) -> Result<(), AppError> {
    if !config.is_object() {
        return Err(AppError::Validation(format!("{view_type} view config must be a JSON object")));
    }
    Ok(())
}

pub(super) fn validate_optional_field(
    config: &Value,
    key: &str,
    allowed_types: &[FieldType],
    fields: &[custom_table_fields::Model],
) -> Result<(), AppError> {
    let Some(value) = config.get(key) else { return Ok(()); };
    let uuid = value.as_str().and_then(|value| uuid::Uuid::parse_str(value).ok())
        .ok_or_else(|| AppError::Validation(format!("'{key}' must be a valid field UUID")))?;
    let field = fields.iter().find(|field| field.uuid == uuid)
        .ok_or_else(|| AppError::Validation(format!("field {uuid} does not belong to this table")))?;
    let field_type = FieldType::from_str(&field.r#type)
        .map_err(|error| AppError::Validation(error.to_string()))?;
    if !allowed_types.contains(&field_type) {
        return Err(AppError::Validation(format!("field '{}' has an incompatible type for '{key}'", field.name)));
    }
    Ok(())
}
use std::str::FromStr;
