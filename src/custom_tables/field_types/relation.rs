use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::{FieldFilterOperator, FieldTypeError};

#[derive(Debug, Default)]
pub struct RelationFieldType;

pub static RELATION_FIELD_TYPE: RelationFieldType = RelationFieldType;

impl FieldTypeDefinition for RelationFieldType {
    fn name(&self) -> &'static str {
        "relation"
    }

    fn validate_props(&self, props: &Value) -> Result<(), FieldTypeError> {
        let table_uuid = props.get("table_uuid").ok_or_else(|| {
            FieldTypeError::MissingRequiredProp("table_uuid".to_string())
        })?;

        if !table_uuid.is_string() {
            return Err(FieldTypeError::InvalidProps(
                "relation table_uuid must be a string".to_string(),
            ));
        }

        Ok(())
    }

    fn validate_value(&self, value: &Value, props: &Value) -> Result<(), FieldTypeError> {
        self.validate_props(props)?;

        if !value.is_string() && !value.is_number() && !value.is_null() {
            return Err(FieldTypeError::InvalidProps(
                "relation value must be a string, a number, or null".to_string(),
            ));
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
                            FieldTypeError::InvalidProps("in filter array must contain strings".to_string())
                        })?;
                        Ok(format!("'{}'", escape_sql_string(value)))
                    })
                    .collect::<Result<Vec<_>, FieldTypeError>>()?;
                Ok(format!("{expr} IN ({})", items.join(", ")))
            }
            _ => Err(FieldTypeError::InvalidProps(format!(
                "operator {} is not supported for relation filters",
                operator.as_str()
            ))),
        }
    }

    fn postgres_sql_type(&self, _props: &Value) -> Result<String, FieldTypeError> {
        Ok("UUID".to_string())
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
