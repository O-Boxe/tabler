use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::{FieldFilterOperator, FieldTypeError};

#[derive(Debug, Default)]
pub struct BooleanFieldType;

pub static BOOLEAN_FIELD_TYPE: BooleanFieldType = BooleanFieldType;

impl FieldTypeDefinition for BooleanFieldType {
    fn name(&self) -> &'static str {
        "boolean"
    }

    fn validate_props(&self, _props: &Value) -> Result<(), FieldTypeError> {
        Ok(())
    }

    fn validate_value(&self, value: &Value, _props: &Value) -> Result<(), FieldTypeError> {
        if !value.is_boolean() {
            return Err(FieldTypeError::InvalidProps(
                "boolean value must be a boolean".to_string(),
            ));
        }

        Ok(())
    }

    fn matches_filter(
        &self,
        value: &Value,
        operator: FieldFilterOperator,
        expected: &Value,
    ) -> Result<bool, FieldTypeError> {
        match operator {
            FieldFilterOperator::Eq => Ok(value == expected),
            FieldFilterOperator::Ne => Ok(value != expected),
            _ => Err(FieldTypeError::InvalidProps(format!(
                "operator {} is not supported for boolean filters",
                operator.as_str()
            ))),
        }
    }
}
