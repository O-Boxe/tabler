use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::{FieldType, FieldTypeError};

#[derive(Debug, Default)]
pub struct JsonFieldType;

pub static JSON_FIELD_TYPE: JsonFieldType = JsonFieldType;

impl FieldTypeDefinition for JsonFieldType {
    fn name(&self) -> &'static str {
        "json"
    }

    fn parse_import_value(&self, raw: &str, _props: &Value) -> Result<Value, FieldTypeError> {
        serde_json::from_str(raw.trim()).map_err(|error| FieldTypeError::InvalidProps(format!("invalid JSON value: {error}")))
    }

    fn format_export_value(&self, value: &Value, _props: &Value) -> Result<String, FieldTypeError> {
        if value.is_null() {
            return Ok(String::new());
        }

        serde_json::to_string(value).map_err(|error| {
            FieldTypeError::InvalidProps(format!("could not serialize JSON for CSV export: {error}"))
        })
    }

    fn validate_props(&self, props: &Value) -> Result<(), FieldTypeError> {
        FieldType::Json.validate_default_value_props(props)?;

        Ok(())
    }

    fn validate_value(&self, _value: &Value, _props: &Value) -> Result<(), FieldTypeError> {
        Ok(())
    }

    fn postgres_sql_type(&self, _props: &Value) -> Result<String, FieldTypeError> {
        Ok("JSONB".to_string())
    }
}
