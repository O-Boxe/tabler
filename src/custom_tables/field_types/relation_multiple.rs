use std::collections::HashSet;

use serde_json::Value;
use uuid::Uuid;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::{FieldFilterOperator, FieldTypeError};

#[derive(Debug, Default)]
pub struct RelationMultipleFieldType;

impl FieldTypeDefinition for RelationMultipleFieldType {
    fn name(&self) -> &'static str {
        "relation_multiple"
    }

    fn validate_props(&self, props: &Value) -> Result<(), FieldTypeError> {
        let table_uuid = props
            .get("table_uuid")
            .ok_or_else(|| FieldTypeError::MissingRequiredProp("table_uuid".to_string()))?;

        if !table_uuid.is_string() {
            return Err(FieldTypeError::InvalidProps(
                "relation table_uuid must be a string".to_string(),
            ));
        }

        Ok(())
    }

    fn validate_value(&self, value: &Value, props: &Value) -> Result<(), FieldTypeError> {
        self.validate_props(props)?;

        if value.is_null() {
            return Ok(());
        }

        let values = value.as_array().ok_or_else(|| {
            FieldTypeError::InvalidProps(
                "relation_multiple value must be an array of positive record IDs".to_string(),
            )
        })?;
        let mut ids = HashSet::with_capacity(values.len());

        for value in values {
            let id = value.as_i64().filter(|id| *id > 0).ok_or_else(|| {
                FieldTypeError::InvalidProps(
                    "relation_multiple values must be positive integers".to_string(),
                )
            })?;
            if !ids.insert(id) {
                return Err(FieldTypeError::InvalidProps(
                    "relation_multiple values cannot contain duplicate IDs".to_string(),
                ));
            }
        }

        Ok(())
    }

    fn postgres_sql_type(&self, _props: &Value) -> Result<String, FieldTypeError> {
        Ok("JSONB".to_string())
    }

    fn cleanup_field_data_sql(&self, field_uuid: Uuid) -> Option<String> {
        Some(format!(
            "DELETE FROM relation_multiple_values WHERE field_uuid = '{field_uuid}'"
        ))
    }

    fn matches_filter(
        &self,
        value: &Value,
        operator: FieldFilterOperator,
        expected: &Value,
    ) -> Result<bool, FieldTypeError> {
        let values = value.as_array().ok_or_else(|| {
            FieldTypeError::InvalidProps(
                "relation_multiple filter value must be an array".to_string(),
            )
        })?;

        match operator {
            FieldFilterOperator::Contains => {
                let expected_id = expected.as_i64().filter(|id| *id > 0).ok_or_else(|| {
                    FieldTypeError::InvalidProps(
                        "contains requires a positive record ID".to_string(),
                    )
                })?;
                Ok(values
                    .iter()
                    .any(|value| value.as_i64() == Some(expected_id)))
            }
            FieldFilterOperator::In => {
                let expected_ids = expected.as_array().ok_or_else(|| {
                    FieldTypeError::InvalidProps("in filter requires an array".to_string())
                })?;
                let expected_ids = expected_ids
                    .iter()
                    .map(|value| {
                        value.as_i64().filter(|id| *id > 0).ok_or_else(|| {
                            FieldTypeError::InvalidProps(
                                "in filter values must be positive integers".to_string(),
                            )
                        })
                    })
                    .collect::<Result<HashSet<_>, _>>()?;
                Ok(values
                    .iter()
                    .filter_map(Value::as_i64)
                    .any(|id| expected_ids.contains(&id)))
            }
            _ => Err(FieldTypeError::InvalidProps(format!(
                "operator {} is not supported for relation_multiple filters",
                operator.as_str()
            ))),
        }
    }
}
