use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::FieldTypeError;

#[derive(Debug, Default)]
pub struct EmailFieldType;

impl FieldTypeDefinition for EmailFieldType {
    fn name(&self) -> &'static str {
        "email"
    }

    fn parse_import_value(&self, raw: &str, _props: &Value) -> Result<Value, FieldTypeError> {
        Ok(Value::String(raw.trim().to_string()))
    }

    fn validate_props(&self, _props: &Value) -> Result<(), FieldTypeError> {
        Ok(())
    }

    fn validate_value(&self, value: &Value, _props: &Value) -> Result<(), FieldTypeError> {
        let email = value.as_str().ok_or_else(|| {
            FieldTypeError::InvalidProps("email value must be a string".to_string())
        })?;

        if email.contains('@') && email.contains('.') {
            Ok(())
        } else {
            Err(FieldTypeError::InvalidProps(
                "email value must be a valid email address".to_string(),
            ))
        }
    }
}
