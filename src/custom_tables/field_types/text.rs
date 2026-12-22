use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::{FieldFilterOperator, FieldTypeError};

#[derive(Debug, Default)]
pub struct TextFieldType;

pub static TEXT_FIELD_TYPE: TextFieldType = TextFieldType;

fn validate_sql_field_name(field_name: &str) -> Result<String, FieldTypeError> {
    let name = field_name.trim();

    if name.is_empty() {
        return Err(FieldTypeError::InvalidProps(
            "field name cannot be empty".to_string(),
        ));
    }

    if !name.chars().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_') {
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

impl FieldTypeDefinition for TextFieldType {
    fn name(&self) -> &'static str {
        "text"
    }

    fn parse_import_value(&self, raw: &str, _props: &Value) -> Result<Value, FieldTypeError> {
        Ok(Value::String(raw.to_string()))
    }

    fn parse_import_value(&self, raw: &str, _props: &Value) -> Result<Value, FieldTypeError> {
        Ok(Value::String(raw.to_string()))
    }

    fn validate_props(&self, props: &Value) -> Result<(), FieldTypeError> {
        if let Some(min_length) = props.get("min_length") {
            if !min_length.is_u64() {
                return Err(FieldTypeError::InvalidProps(
                    "text min_length must be an integer".to_string(),
                ));
            }
        }

        if let Some(max_length) = props.get("max_length") {
            if !max_length.is_u64() {
                return Err(FieldTypeError::InvalidProps(
                    "text max_length must be an integer".to_string(),
                ));
            }
        }

        if let Some(multiline) = props.get("multiline") {
            if !multiline.is_boolean() {
                return Err(FieldTypeError::InvalidProps(
                    "text multiline must be an boolean".to_string(),
                ));
            }
        }

        Ok(())
    }

    fn validate_value(&self, value: &Value, props: &Value) -> Result<(), FieldTypeError> {
        self.validate_props(props)?;

        let text = value.as_str().ok_or_else(|| {
            FieldTypeError::InvalidProps("text value must be a string".to_string())
        })?;

        if let Some(min_length) = props.get("min_length") {
            let min_length = min_length.as_u64().unwrap_or(0) as usize;
            if text.len() < min_length {
                return Err(FieldTypeError::InvalidProps(
                    format!("text length must be >= {min_length}"),
                ));
            }
        }

        if let Some(max_length) = props.get("max_length") {
            let max_length = max_length.as_u64().unwrap_or(0) as usize;
            if text.len() > max_length {
                return Err(FieldTypeError::InvalidProps(
                    format!("text length must be <= {max_length}"),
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
        let safe_field_name = validate_sql_field_name(field_name)?;
        let value = expected.as_str().ok_or_else(|| {
            FieldTypeError::InvalidProps(format!(
                "operator {} requires a string value",
                operator.as_str()
            ))
        })?;

        let escaped = escape_sql_string(value);
        let expr = safe_field_name;

        match operator {
            FieldFilterOperator::Eq => Ok(format!("{expr} = '{}'", escaped)),
            FieldFilterOperator::Ne => Ok(format!("{expr} <> '{}'", escaped)),
            FieldFilterOperator::Contains => Ok(format!(
                "LOWER({expr}) LIKE '%{}%'",
                escaped.to_ascii_lowercase()
            )),
            FieldFilterOperator::StartsWith => Ok(format!(
                "LOWER({expr}) LIKE '{}%'",
                escaped.to_ascii_lowercase()
            )),
            FieldFilterOperator::EndsWith => Ok(format!(
                "LOWER({expr}) LIKE '%{}'",
                escaped.to_ascii_lowercase()
            )),
            FieldFilterOperator::In => {
                let array = expected.as_array().ok_or_else(|| {
                    FieldTypeError::InvalidProps("in filter requires an array".to_string())
                })?;
                let values = array
                    .iter()
                    .map(|item| {
                        let s = item.as_str().unwrap_or("");
                        format!("'{}'", escape_sql_string(s))
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                Ok(format!("{expr} IN ({values})"))
            }
            _ => Err(FieldTypeError::InvalidProps(format!(
                "operator {} is not supported for text filters",
                operator.as_str()
            ))),
        }
    }

    fn matches_filter(&self, value: &Value, operator: FieldFilterOperator, expected: &Value) -> Result<bool, FieldTypeError> {
        match operator {
            FieldFilterOperator::Eq => Ok(value == expected),
            FieldFilterOperator::Ne => Ok(value != expected),
            FieldFilterOperator::Contains => {
                let text = value.as_str().ok_or_else(|| FieldTypeError::InvalidProps("text filter value must be a string".to_string()))?;
                let needle = expected.as_str().ok_or_else(|| FieldTypeError::InvalidProps("contains filter requires a string".to_string()))?;
                Ok(text.contains(needle))
            }
            FieldFilterOperator::StartsWith => {
                let text = value.as_str().ok_or_else(|| FieldTypeError::InvalidProps("text filter value must be a string".to_string()))?;
                let prefix = expected.as_str().ok_or_else(|| FieldTypeError::InvalidProps("starts_with filter requires a string".to_string()))?;
                Ok(text.starts_with(prefix))
            }
            FieldFilterOperator::EndsWith => {
                let text = value.as_str().ok_or_else(|| FieldTypeError::InvalidProps("text filter value must be a string".to_string()))?;
                let suffix = expected.as_str().ok_or_else(|| FieldTypeError::InvalidProps("ends_with filter requires a string".to_string()))?;
                Ok(text.ends_with(suffix))
            }
            FieldFilterOperator::In => {
                let values = expected.as_array().ok_or_else(|| FieldTypeError::InvalidProps("in filter requires an array".to_string()))?;
                Ok(values.iter().any(|candidate| value == candidate))
            }
            _ => Err(FieldTypeError::InvalidProps(format!(
                "operator {} is not supported for text filters",
                operator.as_str()
            ))),
        }
    }

    fn postgres_sql_type(&self, _props: &Value) -> Result<String, FieldTypeError> {
        Ok("TEXT".to_string())
    }
}
