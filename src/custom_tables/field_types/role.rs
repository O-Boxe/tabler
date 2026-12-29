use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::{FieldType, FieldFilterOperator, FieldTypeError};

#[derive(Debug, Default)]
pub struct RoleFieldType;

pub static SELECT_FIELD_TYPE: RoleFieldType = RoleFieldType;

impl FieldTypeDefinition for RoleFieldType {
    fn name(&self) -> &'static str {
        "role"
    }

    fn parse_import_value(&self, raw: &str, _props: &Value) -> Result<Value, FieldTypeError> {
        Ok(Value::String(raw.trim().to_string()))
    }

    fn validate_props(&self, props: &Value) -> Result<(), FieldTypeError> {
        FieldType::Role.validate_default_value_props(props)?;

        Ok(())
    }

    fn validate_value(&self, value: &Value, props: &Value) -> Result<(), FieldTypeError> {
        self.validate_props(props)?;

        if value.is_null() {
            return Ok(());
        }

        // verifier si le role existe

        Ok(())
    }

    fn build_sql_filter(
        &self,
        field_name: &str,
        operator: FieldFilterOperator,
        expected: &Value,
    ) -> Result<String, FieldTypeError> {
        let expr = sanitize_sql_field_name(field_name)?;

        match operator {
            FieldFilterOperator::Eq | FieldFilterOperator::Ne => {
                let value = expected.as_str().ok_or_else(|| {
                    FieldTypeError::InvalidProps(format!(
                        "operator {} requires a string value",
                        operator.as_str()
                    ))
                })?;
                let comparison = if operator == FieldFilterOperator::Eq {
                    "="
                } else {
                    "<>"
                };
                Ok(format!(
                    "{expr} {comparison} '{}'",
                    escape_sql_string(value)
                ))
            }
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
            FieldFilterOperator::Contains => {
                let value = expected.as_str().ok_or_else(|| {
                    FieldTypeError::InvalidProps(
                        "contains operator requires a string value".to_string(),
                    )
                })?;
                Ok(format!(
                    "LOWER({expr}) LIKE '%{}%'",
                    escape_sql_string(&value.to_ascii_lowercase())
                ))
            }
            _ => Err(FieldTypeError::InvalidProps(format!(
                "operator {} is not supported for select filters",
                operator.as_str()
            ))),
        }
    }

    fn postgres_sql_type(&self, _props: &Value) -> Result<String, FieldTypeError> {
        Ok("TEXT".to_string())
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
    use serde_json::json;

    #[test]
    fn null_is_a_valid_select_value() {
        assert!(RoleFieldType
            .validate_value(&Value::Null, &json!({ "options": ["a", "b"] }))
            .is_ok());
    }

    #[test]
    fn non_null_select_values_must_match_an_option() {
        assert!(RoleFieldType
            .validate_value(
                &json!("missing"),
                &json!({ "options": ["a", "b"] })
            )
            .is_err());
    }

    #[test]
    fn contains_filter_matches_partial_text_case_insensitively() {
        assert_eq!(
            RoleFieldType
                .build_sql_filter(
                    "status",
                    FieldFilterOperator::Contains,
                    &json!("Act")
                )
                .unwrap(),
            "LOWER(status) LIKE '%act%'"
        );
    }
}
