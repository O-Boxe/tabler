use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::{FieldFilterOperator, FieldTypeError};

#[derive(Debug, Default)]
pub struct NumberFieldType;

pub static NUMBER_FIELD_TYPE: NumberFieldType = NumberFieldType;

impl FieldTypeDefinition for NumberFieldType {
    fn name(&self) -> &'static str {
        "number"
    }

    fn validate_props(&self, props: &Value) -> Result<(), FieldTypeError> {
        if let Some(min) = props.get("min") {
            if !min.is_number() {
                return Err(FieldTypeError::InvalidProps(
                    "number min must be numeric".to_string(),
                ));
            }
        }

        if let Some(max) = props.get("max") {
            if !max.is_number() {
                return Err(FieldTypeError::InvalidProps(
                    "number max must be numeric".to_string(),
                ));
            }
        }

        Ok(())
    }

    fn validate_value(&self, value: &Value, props: &Value) -> Result<(), FieldTypeError> {
        self.validate_props(props)?;

        if !value.is_number() {
            return Err(FieldTypeError::InvalidProps(
                "number value must be numeric".to_string(),
            ));
        }

        if let Some(min) = props.get("min") {
            let min = min.as_f64().unwrap_or(f64::NAN);
            let value = value.as_f64().unwrap_or(f64::NAN);
            if value < min {
                return Err(FieldTypeError::InvalidProps(
                    "number must be greater than or equal to min".to_string(),
                ));
            }
        }

        if let Some(max) = props.get("max") {
            let max = max.as_f64().unwrap_or(f64::INFINITY);
            let value = value.as_f64().unwrap_or(f64::INFINITY);
            if value > max {
                return Err(FieldTypeError::InvalidProps(
                    "number must be less than or equal to max".to_string(),
                ));
            }
        }

        Ok(())
    }

    fn build_sql_filter(
        &self,
        field_name: &str,
        operator: FieldFilterOperator,
        expected: &Value,
    ) -> Result<String, FieldTypeError> {
        let expr = format!("values ->> '{}'", field_name.replace("'", "''"));
        let num = expected.as_f64().ok_or_else(|| {
            FieldTypeError::InvalidProps("numeric filter requires a numeric value".to_string())
        })?;

        match operator {
            FieldFilterOperator::Eq => Ok(format!("CAST({expr} AS NUMERIC) = {num}")),
            FieldFilterOperator::Ne => Ok(format!("CAST({expr} AS NUMERIC) <> {num}")),
            FieldFilterOperator::Gt => Ok(format!("CAST({expr} AS NUMERIC) > {num}")),
            FieldFilterOperator::Gte => Ok(format!("CAST({expr} AS NUMERIC) >= {num}")),
            FieldFilterOperator::Lt => Ok(format!("CAST({expr} AS NUMERIC) < {num}")),
            FieldFilterOperator::Lte => Ok(format!("CAST({expr} AS NUMERIC) <= {num}")),
            FieldFilterOperator::In => {
                let values = expected.as_array().ok_or_else(|| {
                    FieldTypeError::InvalidProps("in filter requires an array".to_string())
                })?;
                let serialized = values
                    .iter()
                    .map(|item| item.as_f64().map(|v| v.to_string()).unwrap_or_default())
                    .filter(|value| !value.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ");
                Ok(format!("CAST({expr} AS NUMERIC) IN ({serialized})"))
            }
            _ => Err(FieldTypeError::InvalidProps(format!(
                "operator {} is not supported for numeric filters",
                operator.as_str()
            ))),
        }
    }

    fn matches_filter(
        &self,
        value: &Value,
        operator: FieldFilterOperator,
        expected: &Value,
    ) -> Result<bool, FieldTypeError> {
        let left = value
            .as_f64()
            .ok_or_else(|| FieldTypeError::InvalidProps("numeric filter value must be numeric".to_string()))?;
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
                "operator {} is not supported for numeric filters",
                operator.as_str()
            ))),
        }
    }
}
