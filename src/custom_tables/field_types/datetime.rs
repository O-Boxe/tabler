use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::FieldTypeError;

#[derive(Debug, Default)]
pub struct DateTimeFieldType;

pub static DATETIME_FIELD_TYPE: DateTimeFieldType = DateTimeFieldType;

impl FieldTypeDefinition for DateTimeFieldType {
    fn name(&self) -> &'static str {
        "datetime"
    }

    fn validate_props(&self, _props: &Value) -> Result<(), FieldTypeError> {
        Ok(())
    }

    fn validate_value(&self, value: &Value, _props: &Value) -> Result<(), FieldTypeError> {
        let text = value.as_str().ok_or_else(|| {
            FieldTypeError::InvalidProps("datetime value must be a string".to_string())
        })?;

        chrono::DateTime::parse_from_rfc3339(text)
            .map(|_| ())
            .map_err(|_| {
                FieldTypeError::InvalidProps(
                    "datetime value must respect RFC3339 format".to_string(),
                )
            })
    }
}
