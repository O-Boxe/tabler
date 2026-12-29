use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::{FieldType, FieldFilterOperator, FieldTypeError};

#[derive(Debug, Default)]
pub struct DateTimeFieldType;

pub static DATETIME_FIELD_TYPE: DateTimeFieldType = DateTimeFieldType;

impl FieldTypeDefinition for DateTimeFieldType {
    fn name(&self) -> &'static str {
        "date_time"
    }

    fn parse_import_value(&self, raw: &str, _props: &Value) -> Result<Value, FieldTypeError> {
        Ok(Value::String(raw.trim().to_string()))
    }

    fn validate_props(&self, props: &Value) -> Result<(), FieldTypeError> {
        FieldType::DateTime.validate_default_value_props(props)?;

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
            FieldFilterOperator::Gt => Ok(format!("{expr} > {literal}")),
            FieldFilterOperator::Gte => Ok(format!("{expr} >= {literal}")),
            FieldFilterOperator::Lt => Ok(format!("{expr} < {literal}")),
            FieldFilterOperator::Lte => Ok(format!("{expr} <= {literal}")),
            FieldFilterOperator::In => {
                let values = expected.as_array().ok_or_else(|| {
                    FieldTypeError::InvalidProps("in filter requires an array".to_string())
                })?;
                let items = values
                    .iter()
                    .map(|item| {
                        let value = item.as_str().ok_or_else(|| {
                            FieldTypeError::InvalidProps("in filter array must contain strings".to_string())
                        })?;
                        Ok(format!("'{}'", escape_sql_string(value)))
                    })
                    .collect::<Result<Vec<_>, FieldTypeError>>()?;
                Ok(format!("{expr} IN ({})", items.join(", ")))
            }
            _ => Err(FieldTypeError::InvalidProps(format!(
                "operator {} is not supported for datetime filters",
                operator.as_str()
            ))),
        }
    }

    fn postgres_sql_type(&self, _props: &Value) -> Result<String, FieldTypeError> {
        Ok("TIMESTAMPTZ".to_string())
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
