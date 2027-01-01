use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::{FieldType, FieldFilterOperator, FieldTypeError};

#[derive(Debug, Default)]
pub struct NumberFieldType;

pub static NUMBER_FIELD_TYPE: NumberFieldType = NumberFieldType;

use super::{FieldTransformationDefinition, TransformationArgumentDefinition};
impl FieldTypeDefinition for NumberFieldType {
    fn supported_transformations(&self) -> Vec<FieldTransformationDefinition> {
        vec![FieldTransformationDefinition { name: "number-format", label: "Format numérique", description: "Affiche un nombre avec un nombre fixe de décimales.", arguments: vec![TransformationArgumentDefinition { name: "decimals", label: "Décimales", required: true, options: vec![] }] }]
    }
    fn apply_transformation(&self, value: Value, expression: &str) -> Result<Value, FieldTypeError> {
        if value.is_null() { return Ok(value); }
        let (name, raw) = expression.split_once(':').unwrap_or((expression, ""));
        if name.trim() != "number-format" { return Err(FieldTypeError::InvalidProps(format!("transformation '{}' inconnue pour number", name))); }
        let decimals: usize = raw.trim().parse().map_err(|_| FieldTypeError::InvalidProps("number-format attend le nombre de décimales".into()))?;
        if decimals > 12 { return Err(FieldTypeError::InvalidProps("maximum 12 décimales".into())); }
        let number = value.as_f64().ok_or_else(|| FieldTypeError::InvalidProps("number-format attend un nombre".into()))?;
        Ok(Value::String(format!("{number:.decimals$}")))
    }
    fn name(&self) -> &'static str {
        "number"
    }

    fn parse_import_value(&self, raw: &str, _props: &Value) -> Result<Value, FieldTypeError> {
        raw.trim().parse::<i64>().map(Value::from).map_err(|_| FieldTypeError::InvalidProps(format!("'{}' is not a valid integer", raw)))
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

        FieldType::Number.validate_default_value_props(props)?;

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
        let expr = sanitize_sql_field_name(field_name)?;
        let num = expected.as_f64().ok_or_else(|| {
            FieldTypeError::InvalidProps("numeric filter requires a numeric value".to_string())
        })?;

        match operator {
            FieldFilterOperator::Eq => Ok(format!("{expr} = {num}")),
            FieldFilterOperator::Ne => Ok(format!("{expr} <> {num}")),
            FieldFilterOperator::Gt => Ok(format!("{expr} > {num}")),
            FieldFilterOperator::Gte => Ok(format!("{expr} >= {num}")),
            FieldFilterOperator::Lt => Ok(format!("{expr} < {num}")),
            FieldFilterOperator::Lte => Ok(format!("{expr} <= {num}")),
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
                Ok(format!("{expr} IN ({serialized})"))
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

    fn postgres_sql_type(&self, _props: &Value) -> Result<String, FieldTypeError> {
        Ok("DOUBLE PRECISION".to_string())
    }
}

fn sanitize_sql_field_name(field_name: &str) -> Result<String, FieldTypeError> {
    let name = field_name.trim();
    if name.is_empty() {
        return Err(FieldTypeError::InvalidProps(
            "field name cannot be empty".to_string(),
        ));
    }

    if !name
        .chars()
        .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
    {
        return Err(FieldTypeError::InvalidProps(format!(
            "invalid field name '{}': only lowercase letters, numbers and underscores are allowed",
            field_name
        )));
    }

    if name.starts_with(|ch: char| ch.is_ascii_digit()) {
        return Err(FieldTypeError::InvalidProps(format!(
            "invalid field name '{}': it must start with a letter or underscore",
            field_name
        )));
    }

    Ok(name.to_string())
}
