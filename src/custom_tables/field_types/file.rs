use serde_json::Value;
use uuid::Uuid;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::{FieldFilterOperator, FieldType, FieldTypeError};

#[derive(Debug, Default)]
pub struct FileFieldType;

impl FieldTypeDefinition for FileFieldType {
    fn name(&self) -> &'static str {
        "file"
    }

    fn parse_import_value(&self, raw: &str, _props: &Value) -> Result<Value, FieldTypeError> {
        let id = Uuid::parse_str(raw.trim()).map_err(|_| {
            FieldTypeError::InvalidProps(format!("'{}' is not a valid file UUID", raw))
        })?;
        Ok(Value::String(id.to_string()))
    }

    fn validate_props(&self, props: &Value) -> Result<(), FieldTypeError> {
        FieldType::File.validate_default_value_props(props)
    }

    fn validate_value(&self, value: &Value, _props: &Value) -> Result<(), FieldTypeError> {
        // Removing a file stores SQL NULL in the custom table column.
        if value.is_null() {
            return Ok(());
        }

        let text = value.as_str().ok_or_else(|| {
            FieldTypeError::InvalidProps("file value must be a UUID string".to_string())
        })?;
        Uuid::parse_str(text).map(|_| ()).map_err(|_| {
            FieldTypeError::InvalidProps("file value must be a valid UUID".to_string())
        })
    }

    fn build_sql_filter(
        &self,
        field_name: &str,
        operator: FieldFilterOperator,
        expected: &Value,
    ) -> Result<String, FieldTypeError> {
        let name = field_name.trim();
        if name.is_empty()
            || !name.chars().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
            || name.starts_with(|ch: char| ch.is_ascii_digit())
        {
            return Err(FieldTypeError::InvalidProps("invalid file field name".to_string()));
        }

        let parse = |value: &Value| -> Result<Uuid, FieldTypeError> {
            value.as_str()
                .and_then(|text| Uuid::parse_str(text).ok())
                .ok_or_else(|| FieldTypeError::InvalidProps("file filter value must be a valid UUID".to_string()))
        };

        match operator {
            FieldFilterOperator::Eq | FieldFilterOperator::Ne => {
                let value = parse(expected)?;
                let comparison = if operator == FieldFilterOperator::Eq { "=" } else { "<>" };
                Ok(format!("{name} {comparison} '{value}'"))
            }
            FieldFilterOperator::In => {
                let values = expected.as_array().ok_or_else(|| {
                    FieldTypeError::InvalidProps("in filter requires an array".to_string())
                })?;
                let values = values.iter().map(|value| parse(value).map(|id| format!("'{id}'")))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(format!("{name} IN ({})", values.join(", ")))
            }
            _ => Err(FieldTypeError::InvalidProps(format!(
                "operator {} is not supported for file filters", operator.as_str()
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
        if value.is_null() {
            return Ok(false);
        }
        let parse = |value: &Value| -> Result<Uuid, FieldTypeError> {
            value.as_str()
                .and_then(|text| Uuid::parse_str(text).ok())
                .ok_or_else(|| FieldTypeError::InvalidProps("file filter value must be a valid UUID".to_string()))
        };
        let current = parse(value)?;
        match operator {
            FieldFilterOperator::Eq => Ok(current == parse(expected)?),
            FieldFilterOperator::Ne => Ok(current != parse(expected)?),
            FieldFilterOperator::In => {
                let values = expected.as_array().ok_or_else(|| {
                    FieldTypeError::InvalidProps("in filter requires an array".to_string())
                })?;
                Ok(values.iter().map(parse).collect::<Result<Vec<_>, _>>()?.contains(&current))
            }
            _ => Err(FieldTypeError::InvalidProps(format!(
                "operator {} is not supported for file filters", operator.as_str()
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_values_must_be_valid_uuids() {
        let id = Uuid::new_v4();
        assert!(FileFieldType.validate_value(&Value::String(id.to_string()), &Value::Null).is_ok());
        assert!(FileFieldType.validate_value(&Value::String("invalid".into()), &Value::Null).is_err());
    }

    #[test]
    fn file_field_uses_uuid_storage_and_import() {
        let id = Uuid::new_v4();
        assert_eq!(FileFieldType.postgres_sql_type(&Value::Null).unwrap(), "UUID");
        assert_eq!(
            FileFieldType.parse_import_value(&id.to_string(), &Value::Null).unwrap(),
            Value::String(id.to_string())
        );
    }
}
