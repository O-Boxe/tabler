use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::{FieldType, FieldFilterOperator, FieldTypeError};

#[derive(Debug, Default)]
pub struct DecimalFieldType;

pub static DECIMAL_FIELD_TYPE: DecimalFieldType = DecimalFieldType;

use super::{FieldTransformationDefinition, TransformationArgumentDefinition};
impl FieldTypeDefinition for DecimalFieldType {
    fn supported_transformations(&self) -> Vec<FieldTransformationDefinition> {
        vec![FieldTransformationDefinition { name: "number-format", label: "Format numérique", description: "Affiche un nombre avec un nombre fixe de décimales.", arguments: vec![TransformationArgumentDefinition { name: "decimals", label: "Décimales", required: true, options: vec![] }] }]
    }
    fn apply_transformation(&self, value: Value, expression: &str) -> Result<Value, FieldTypeError> {
        if value.is_null() { return Ok(value); }
        let (name, raw) = expression.split_once(':').unwrap_or((expression, ""));
        if name.trim() != "number-format" { return Err(FieldTypeError::InvalidProps(format!("transformation '{}' inconnue pour decimal", name))); }
        let decimals: usize = raw.trim().parse().map_err(|_| FieldTypeError::InvalidProps("number-format attend le nombre de décimales".into()))?;
        if decimals > 12 { return Err(FieldTypeError::InvalidProps("maximum 12 décimales".into())); }
        let number = value.as_f64().ok_or_else(|| FieldTypeError::InvalidProps("number-format attend un nombre".into()))?;
        Ok(Value::String(format!("{number:.decimals$}")))
    }
    fn name(&self) -> &'static str {
        "decimal"
    }

    fn parse_import_value(&self, raw: &str, _props: &Value) -> Result<Value, FieldTypeError> {
        { let parsed = raw.trim().replace(',', ".").parse::<f64>().map_err(|_| FieldTypeError::InvalidProps(format!("'{}' is not a valid decimal", raw)))?; serde_json::Number::from_f64(parsed).map(Value::Number).ok_or_else(|| FieldTypeError::InvalidProps(format!("'{}' is not a finite decimal", raw))) }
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

        if let (Some(min), Some(max)) = (
            props.get("min").and_then(Value::as_f64),
            props.get("max").and_then(Value::as_f64),
        ) {
            if min > max {
                return Err(FieldTypeError::InvalidProps(
                    "decimal min must be less than or equal to max".to_string(),
                ));
            }
        }

        FieldType::Decimal.validate_default_value_props(props)?;

        Ok(())
    }

    fn validate_value(&self, value: &Value, props: &Value) -> Result<(), FieldTypeError> {
        self.validate_props(props)?;

        let value = value.as_f64().ok_or_else(|| {
            FieldTypeError::InvalidProps("decimal value must be numeric".to_string())
        })?;

        if props
            .get("min")
            .and_then(Value::as_f64)
            .is_some_and(|min| value < min)
        {
            return Err(FieldTypeError::InvalidProps(
                "decimal must be greater than or equal to min".to_string(),
            ));
        }

        if props
            .get("max")
            .and_then(Value::as_f64)
            .is_some_and(|max| value > max)
        {
            return Err(FieldTypeError::InvalidProps(
                "decimal must be less than or equal to max".to_string(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn decimal_values_respect_configured_minimum_and_maximum() {
        assert!(DecimalFieldType
            .validate_value(&json!(0.75), &json!({"min": 0, "max": 1}))
            .is_ok());
        assert!(DecimalFieldType
            .validate_value(&json!(1.01), &json!({"min": 0, "max": 1}))
            .is_err());
        assert!(DecimalFieldType
            .validate_value(&json!(100.01), &json!({"min": 0, "max": 100}))
            .is_err());
    }
}
