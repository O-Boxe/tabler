use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::FieldTypeError;

#[derive(Debug, Default)]
pub struct JsonFieldType;

pub static JSON_FIELD_TYPE: JsonFieldType = JsonFieldType;

impl FieldTypeDefinition for JsonFieldType {
    fn name(&self) -> &'static str {
        "json"
    }

    fn validate_props(&self, _props: &Value) -> Result<(), FieldTypeError> {
        Ok(())
    }

    fn validate_value(&self, _value: &Value, _props: &Value) -> Result<(), FieldTypeError> {
        Ok(())
    }

    fn postgres_sql_type(&self, _props: &Value) -> Result<String, FieldTypeError> {
        Ok("JSONB".to_string())
    }
}
