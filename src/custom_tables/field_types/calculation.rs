use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::FieldTypeError;

#[derive(Debug, Default)]
pub struct CalculationFieldType;

impl FieldTypeDefinition for CalculationFieldType {
    fn name(&self) -> &'static str {
        "calculation"
    }

    fn validate_props(&self, props: &Value) -> Result<(), FieldTypeError> {
        required_field_name(props, "left_field")?;
        required_field_name(props, "right_field")?;
        operation(props)?;
        Ok(())
    }

    fn validate_value(&self, value: &Value, props: &Value) -> Result<(), FieldTypeError> {
        self.validate_props(props)?;
        if value.is_null() || value.as_f64().is_some() {
            Ok(())
        } else {
            Err(FieldTypeError::InvalidProps(
                "calculation value must be numeric or null".to_string(),
            ))
        }
    }

    fn postgres_sql_type(&self, _props: &Value) -> Result<String, FieldTypeError> {
        Ok("DOUBLE PRECISION".to_string())
    }

    fn before_record_create(
        &self,
        _value: Option<&Value>,
        _props: &Value,
    ) -> Result<Option<Value>, FieldTypeError> {
        Ok(None)
    }

    fn before_record_update(
        &self,
        _previous: Option<&Value>,
        _next: Option<&Value>,
        _props: &Value,
    ) -> Result<Option<Value>, FieldTypeError> {
        Ok(None)
    }
}

pub fn calculate_value(
    props: &Value,
    left: Option<&Value>,
    right: Option<&Value>,
    right_max: Option<f64>,
) -> Result<Value, FieldTypeError> {
    let operation = operation(props)?;
    let left = numeric_operand_or_zero(left, "left")?;
    let right = numeric_operand_or_zero(right, "right")?;
    let result = match operation {
        "add" => left + right,
        "subtract" => left - right,
        "multiply" => left * right,
        "ratio" => left * right,
        "percentage" if right_max.is_some_and(|max| max <= 1.0) => left * right,
        "percentage" => left * right / 100.0,
        "divide" if right != 0.0 => left / right,
        "divide" => {
            return Err(FieldTypeError::InvalidProps(
                "calculation cannot divide by zero".to_string(),
            ))
        }
        _ => unreachable!("operation is validated"),
    };

    serde_json::Number::from_f64(result)
        .map(Value::Number)
        .ok_or_else(|| FieldTypeError::InvalidProps("calculation result is not finite".to_string()))
}

fn numeric_operand_or_zero(value: Option<&Value>, side: &str) -> Result<f64, FieldTypeError> {
    match value {
        None | Some(Value::Null) => Ok(0.0),
        Some(value) => value.as_f64().ok_or_else(|| {
            FieldTypeError::InvalidProps(format!("calculation {side} field must be numeric"))
        }),
    }
}

pub fn required_field_name<'a>(props: &'a Value, name: &str) -> Result<&'a str, FieldTypeError> {
    let value = props
        .get(name)
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| FieldTypeError::MissingRequiredProp(name.to_string()))?;
    if !value
        .chars()
        .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
        || value.starts_with(|ch: char| ch.is_ascii_digit())
    {
        return Err(FieldTypeError::InvalidProps(format!(
            "{name} must be a normalized field name"
        )));
    }
    Ok(value)
}

fn operation(props: &Value) -> Result<&str, FieldTypeError> {
    let value = props
        .get("operation")
        .and_then(Value::as_str)
        .ok_or_else(|| FieldTypeError::MissingRequiredProp("operation".to_string()))?;
    match value {
        "add" | "subtract" | "multiply" | "divide" | "ratio" | "percentage" => Ok(value),
        _ => Err(FieldTypeError::InvalidProps(
            "calculation operation must be add, subtract, multiply, divide, ratio, or percentage"
                .to_string(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn calculation_treats_missing_or_null_inputs_as_zero() {
        let props = json!({
            "left_field": "price",
            "right_field": "quantity",
            "operation": "ratio"
        });
        assert_eq!(
            calculate_value(&props, Some(&json!(4)), Some(&json!(2)), None).unwrap(),
            json!(8.0)
        );
        assert_eq!(
            calculate_value(&props, Some(&Value::Null), Some(&json!(2)), None).unwrap(),
            json!(0.0)
        );
        assert_eq!(
            calculate_value(&props, None, Some(&json!(2)), None).unwrap(),
            json!(0.0)
        );
    }

    #[test]
    fn calculation_rejects_division_by_zero() {
        let props = json!({
            "left_field": "price",
            "right_field": "quantity",
            "operation": "divide"
        });
        assert!(calculate_value(&props, Some(&json!(4)), Some(&json!(0)), None).is_err());
    }

    #[test]
    fn percentage_accepts_both_fraction_and_whole_percent_scales() {
        let props = json!({
            "left_field": "price",
            "right_field": "discount",
            "operation": "percentage"
        });

        assert_eq!(
            calculate_value(&props, Some(&json!(200)), Some(&json!(0.25)), Some(1.0)).unwrap(),
            json!(50.0)
        );
        assert_eq!(
            calculate_value(&props, Some(&json!(200)), Some(&json!(25)), Some(100.0)).unwrap(),
            json!(50.0)
        );
        assert_eq!(
            calculate_value(&props, Some(&json!(200)), Some(&json!(1)), Some(100.0)).unwrap(),
            json!(2.0)
        );
    }
}
