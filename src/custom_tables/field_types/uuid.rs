use serde_json::Value;
use uuid::Uuid;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::{FieldFilterOperator, FieldTypeError};

#[derive(Debug, Default)]
pub struct UuidFieldType;

impl FieldTypeDefinition for UuidFieldType {
    fn name(&self) -> &'static str {
        "uuid"
    }

    fn validate_props(&self, _props: &Value) -> Result<(), FieldTypeError> {
        Ok(())
    }

    fn validate_value(&self, value: &Value, _props: &Value) -> Result<(), FieldTypeError> {
        let text = value.as_str().ok_or_else(|| {
            FieldTypeError::InvalidProps("uuid value must be a string".to_string())
        })?;

        Uuid::parse_str(text)
            .map(|_| ())
            .map_err(|_| FieldTypeError::InvalidProps("uuid value must be a valid UUID".to_string()))
    }

    fn before_record_create(
        &self,
        value: Option<&Value>,
        props: &Value,
    ) -> Result<Option<Value>, FieldTypeError> {
        let value = match value {
            Some(Value::Null) | None => Value::String(Uuid::new_v4().to_string()),
            Some(value) => value.clone(),
        };
        self.validate_value(&value, props)?;
        Ok(Some(value))
    }

    fn before_record_update(
        &self,
        _previous: Option<&Value>,
        next: Option<&Value>,
        props: &Value,
    ) -> Result<Option<Value>, FieldTypeError> {
        if let Some(value) = next {
            self.validate_value(value, props)?;
        }
        Ok(next.cloned())
    }

    fn build_sql_filter(
        &self,
        field_name: &str,
        operator: FieldFilterOperator,
        expected: &Value,
    ) -> Result<String, FieldTypeError> {
        let expr = sanitize_sql_field_name(field_name)?;
        let value = expected.as_str().ok_or_else(|| {
            FieldTypeError::InvalidProps(format!(
                "operator {} requires a string value",
                operator.as_str()
            ))
        })?;
        let literal = format!("'{}'", escape_sql_string(value));

        match operator {
            FieldFilterOperator::Eq => Ok(format!("{expr} = {literal}")),
            FieldFilterOperator::Ne => Ok(format!("{expr} <> {literal}")),
            FieldFilterOperator::In => {
                let values = expected.as_array().ok_or_else(|| {
                    FieldTypeError::InvalidProps("in filter requires an array".to_string())
                })?;
                let items = values
                    .iter()
                    .map(|item| {
                        let value = item.as_str().ok_or_else(|| {
                            FieldTypeError::InvalidProps("in filter array must contain UUID strings".to_string())
                        })?;
                        Ok(format!("'{}'", escape_sql_string(value)))
                    })
                    .collect::<Result<Vec<_>, FieldTypeError>>()?;
                Ok(format!("{expr} IN ({})", items.join(", ")))
            }
            _ => Err(FieldTypeError::InvalidProps(format!(
                "operator {} is not supported for uuid filters",
                operator.as_str()
            ))),
        }
    }

    fn postgres_sql_type(&self, _props: &Value) -> Result<String, FieldTypeError> {
        Ok("UUID".to_string())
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
            FieldFilterOperator::In => {
                let values = expected.as_array().ok_or_else(|| {
                    FieldTypeError::InvalidProps("in filter requires an array".to_string())
                })?;
                Ok(values.iter().any(|candidate| value == candidate))
            }
            _ => Err(FieldTypeError::InvalidProps(format!(
                "operator {} is not supported for uuid filters",
                operator.as_str()
            ))),
        }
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

fn escape_sql_string(value: &str) -> String {
    value.replace("'", "''")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn before_record_create_generates_uuid_when_missing() {
        let value = UuidFieldType
            .before_record_create(None, &Value::Null)
            .unwrap()
            .unwrap();
        let generated = Uuid::parse_str(value.as_str().unwrap()).unwrap();

        assert_eq!(value, Value::String(generated.to_string()));
    }

    #[test]
    fn before_record_create_preserves_and_validates_provided_uuid() {
        let provided = Value::String(Uuid::new_v4().to_string());
        let value = UuidFieldType
            .before_record_create(Some(&provided), &Value::Null)
            .unwrap();

        assert_eq!(value, Some(provided));
        assert!(UuidFieldType
            .before_record_create(Some(&Value::String("invalid".to_string())), &Value::Null)
            .is_err());
    }
}
