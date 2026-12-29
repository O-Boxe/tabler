use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::{FieldType, FieldFilterOperator, FieldTypeError};

#[derive(Debug, Default)]
pub struct RelationFieldType;

pub static RELATION_FIELD_TYPE: RelationFieldType = RelationFieldType;

impl FieldTypeDefinition for RelationFieldType {
    fn name(&self) -> &'static str {
        "relation"
    }

    fn parse_import_value(&self, raw: &str, _props: &Value) -> Result<Value, FieldTypeError> {
        let value = raw.trim();

        // accepte les nombre et les nombre a virgule .0
        let id = value
            .parse::<i64>()
            .ok()
            .or_else(|| {
                value
                    .parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite() && n.fract() == 0.0)
                    .and_then(|n| {
                        if n > 0.0 && n <= i64::MAX as f64 {
                            Some(n as i64)
                        } else {
                            None
                        }
                    })
            })
            .filter(|id| *id > 0);

        id.map(Value::from).ok_or_else(|| {
            FieldTypeError::InvalidProps(format!("'{}' is not a valid related record ID", raw))
        })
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

        FieldType::Relation.validate_default_value_props(props)?;

        Ok(())
    }

    fn validate_value(&self, value: &Value, props: &Value) -> Result<(), FieldTypeError> {
        self.validate_props(props)?;

        if value.is_null() || value.as_i64().is_some_and(|id| id > 0) {
            return Ok(());
        }

        Err(FieldTypeError::InvalidProps(
            "relation value must be a positive integer or null".to_string(),
        ))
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
                let id = expected.as_i64().filter(|id| *id > 0).ok_or_else(|| {
                    FieldTypeError::InvalidProps(format!(
                        "operator {} requires a positive integer value",
                        operator.as_str()
                    ))
                })?;
                let comparison = if operator == FieldFilterOperator::Eq {
                    "="
                } else {
                    "<>"
                };
                Ok(format!("{expr} {comparison} {id}"))
            }
            FieldFilterOperator::In => {
                let values = expected.as_array().ok_or_else(|| {
                    FieldTypeError::InvalidProps("in filter requires an array".to_string())
                })?;
                let items = values
                    .iter()
                    .map(|item| {
                        item.as_i64()
                            .filter(|id| *id > 0)
                            .map(|id| id.to_string())
                            .ok_or_else(|| {
                                FieldTypeError::InvalidProps(
                                    "in filter array must contain positive integers".to_string(),
                                )
                            })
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
        Ok("BIGINT".to_string())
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn relation_props() -> Value {
        json!({ "table_uuid": "d3937125-dd6d-418c-bc5f-586359bd8142" })
    }

    #[test]
    fn relation_values_must_be_positive_integer_ids() {
        assert!(RelationFieldType
            .validate_value(&json!(42), &relation_props())
            .is_ok());
        assert!(RelationFieldType
            .validate_value(&Value::Null, &relation_props())
            .is_ok());
        assert!(RelationFieldType
            .validate_value(&json!("42"), &relation_props())
            .is_err());
        assert!(RelationFieldType
            .validate_value(&json!(0), &relation_props())
            .is_err());
    }

    #[test]
    fn relation_filters_use_numeric_ids() {
        assert_eq!(
            RelationFieldType
                .build_sql_filter("related_record", FieldFilterOperator::Eq, &json!(42))
                .unwrap(),
            "related_record = 42"
        );
        assert_eq!(
            RelationFieldType
                .build_sql_filter("related_record", FieldFilterOperator::In, &json!([4, 42]))
                .unwrap(),
            "related_record IN (4, 42)"
        );
    }
}
