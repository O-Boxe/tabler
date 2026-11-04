use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::FieldTypeError;

#[derive(Debug, Default)]
pub struct DateFieldType;

pub static DATE_FIELD_TYPE: DateFieldType = DateFieldType;

impl FieldTypeDefinition for DateFieldType {
    fn name(&self) -> &'static str {
        "date"
    }

    fn validate_props(&self, _props: &Value) -> Result<(), FieldTypeError> {
        Ok(())
    }

    fn validate_value(&self, value: &Value, _props: &Value) -> Result<(), FieldTypeError> {
        let text = value.as_str().ok_or_else(|| {
            FieldTypeError::InvalidProps("date value must be a string".to_string())
        })?;

        chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d")
            .map(|_| ())
            .map_err(|_| FieldTypeError::InvalidProps("date value must be YYYY-MM-DD".to_string()))
    }
}
