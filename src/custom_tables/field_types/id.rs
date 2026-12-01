use serde_json::Value;

use super::{number::NumberFieldType, FieldTypeDefinition};
use crate::custom_tables::field_type::{FieldFilterOperator, FieldTypeError};

#[derive(Debug, Default)]
pub struct IdFieldType;

impl FieldTypeDefinition for IdFieldType {
    fn name(&self) -> &'static str {
        "id"
    }

    fn validate_props(&self, _props: &Value) -> Result<(), FieldTypeError> {
        Ok(())
    }

    fn validate_value(&self, value: &Value, _props: &Value) -> Result<(), FieldTypeError> {
        if value.as_i64().is_some_and(|id| id > 0) {
            Ok(())
        } else {
            Err(FieldTypeError::InvalidProps(
                "id value must be a positive integer".to_string(),
            ))
        }
    }

    fn build_sql_filter(
        &self,
        field_name: &str,
        operator: FieldFilterOperator,
        expected: &Value,
    ) -> Result<String, FieldTypeError> {
        NumberFieldType.build_sql_filter(field_name, operator, expected)
    }

    fn matches_filter(
        &self,
        value: &Value,
        operator: FieldFilterOperator,
        expected: &Value,
    ) -> Result<bool, FieldTypeError> {
        NumberFieldType.matches_filter(value, operator, expected)
    }

    fn postgres_sql_type(&self, _props: &Value) -> Result<String, FieldTypeError> {
        Ok("BIGINT".to_string())
    }
}
