use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::{FieldFilterOperator, FieldTypeError};

#[derive(Debug, Default)]
pub struct DecimalFieldType;

pub static DECIMAL_FIELD_TYPE: DecimalFieldType = DecimalFieldType;

impl FieldTypeDefinition for DecimalFieldType {
    fn name(&self) -> &'static str {
        "decimal"
    }

    fn validate_props(&self, props: &Value) -> Result<(), FieldTypeError> {
        if let Some(min) = props.get("min") {
            if !min.is_number() {
                return Err(FieldTypeError::InvalidProps(
                    "decimal min must be numeric".to_string(),
                ));
            }
        }

        if let Some(max) = props.get("max") {
            if !max.is_number() {
                return Err(FieldTypeError::InvalidProps(
                    "decimal max must be numeric".to_string(),
                ));
            }
        }

        Ok(())
    }

    fn validate_value(&self, value: &Value, props: &Value) -> Result<(), FieldTypeError> {
        self.validate_props(props)?;

        if !value.is_number() {
            return Err(FieldTypeError::InvalidProps(
                "decimal value must be numeric".to_string(),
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
        let left = value
            .as_f64()
            .ok_or_else(|| FieldTypeError::InvalidProps("decimal filter value must be numeric".to_string()))?;
        let right = expected
            .as_f64()
            .ok_or_else(|| FieldTypeError::InvalidProps("filter comparison value must be numeric".to_string()))?;

        match operator {
            FieldFilterOperator::Eq => Ok((left - right).abs() < f64::EPSILON),
            FieldFilterOperator::Ne => Ok((left - right).abs() >= f64::EPSILON),
            FieldFilterOperator::Gt => Ok(left > right),
            FieldFilterOperator::Gte => Ok(left >= right),
            FieldFilterOperator::Lt => Ok(left < right),
            FieldFilterOperator::Lte => Ok(left <= right),
            FieldFilterOperator::In => {
                let values = expected.as_array().ok_or_else(|| {
                    FieldTypeError::InvalidProps("in filter requires an array".to_string())
                })?;
                Ok(values.iter().any(|candidate| {
                    candidate
                        .as_f64()
                        .is_some_and(|v| (left - v).abs() < f64::EPSILON)
                }))
            }
            _ => Err(FieldTypeError::InvalidProps(format!(
                "operator {} is not supported for decimal filters",
                operator.as_str()
            ))),
        }
    }

    fn postgres_sql_type(&self, props: &Value) -> Result<String, FieldTypeError> {
        let precision = props
            .get("precision")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(18);
        let scale = props
            .get("scale")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(2);

        Ok(format!("NUMERIC({precision}, {scale})"))
    }
}
