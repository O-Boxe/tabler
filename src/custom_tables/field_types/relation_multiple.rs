use std::collections::HashSet;

use serde_json::Value;
use uuid::Uuid;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::{FieldType, FieldFilterOperator, FieldTypeError};

#[derive(Debug, Default)]
pub struct RelationMultipleFieldType;

impl FieldTypeDefinition for RelationMultipleFieldType {
    fn name(&self) -> &'static str {
        "relation_multiple"
    }

    fn parse_import_value(&self, raw: &str, _props: &Value) -> Result<Value, FieldTypeError> {
        let mut ids = Vec::new();
        for item in raw.split(',').map(str::trim).filter(|item| !item.is_empty()) {
            let id = item.parse::<i64>().ok().filter(|id| *id > 0).ok_or_else(|| {
                FieldTypeError::InvalidProps(format!("'{}' is not a valid related record ID", item))
            })?;
            ids.push(Value::from(id));
        }
        Ok(Value::Array(ids))
    }

    fn format_export_value(&self, value: &Value, _props: &Value) -> Result<String, FieldTypeError> {
        let Some(ids) = value.as_array() else {
            if value.is_null() {
                return Ok(String::new());
            }
            return Err(FieldTypeError::InvalidProps(
                "relation_multiple export value must be an array".to_string(),
            ));
        };

        let ids = ids.iter().map(|id| {
            id.as_i64().filter(|id| *id > 0).map(|id| id.to_string()).ok_or_else(|| {
                FieldTypeError::InvalidProps("relation_multiple values must be positive integers".to_string())
            })
        }).collect::<Result<Vec<_>, _>>()?;

        Ok(ids.join(", "))
    }

    fn validate_props(&self, props: &Value) -> Result<(), FieldTypeError> {
        let table_uuid = props
            .get("table_uuid")
            .ok_or_else(|| FieldTypeError::MissingRequiredProp("table_uuid".to_string()))?;

        let table_uuid = table_uuid.as_str().ok_or_else(|| {
            FieldTypeError::InvalidProps("relation table_uuid must be a string".to_string())
        })?;
        if Uuid::parse_str(table_uuid).is_err() {
            return Err(FieldTypeError::InvalidProps(
                "relation table_uuid must be a valid UUID".to_string(),
            ));
        }

        let Some(line_management) = props.get("line_management") else {
            return Ok(());
        };
        if line_management.is_null() {
            return Ok(());
        }

        let line_management = line_management.as_object().ok_or_else(|| {
            FieldTypeError::InvalidProps("line_management must be an object".to_string())
        })?;
        let enabled = line_management
            .get("enabled")
            .and_then(Value::as_bool)
            .ok_or_else(|| {
                FieldTypeError::InvalidProps(
                    "line_management.enabled must be a boolean".to_string(),
                )
            })?;
        for boolean_option in [
            "hide_column_labels",
            "hide_field_labels",
            "show_row_numbers",
        ] {
            if line_management
                .get(boolean_option)
                .is_some_and(|value| !value.is_boolean())
            {
                return Err(FieldTypeError::InvalidProps(format!(
                    "line_management.{boolean_option} must be a boolean"
                )));
            }
        }

        match line_management.get("columns") {
            Some(columns) => {
                let columns = columns.as_array().ok_or_else(|| {
                    FieldTypeError::InvalidProps(
                        "line_management.columns must be an array".to_string(),
                    )
                })?;
                // if enabled && columns.is_empty() {
                //     return Err(FieldTypeError::InvalidProps(
                //         "enabled line_management requires at least one column".to_string(),
                //     ));
                // }

                for column in columns {
                    let column = column.as_object().ok_or_else(|| {
                        FieldTypeError::InvalidProps(
                            "line_management columns must be objects".to_string(),
                        )
                    })?;
                    if column
                        .get("label")
                        .and_then(Value::as_str)
                        .is_none_or(|label| label.trim().is_empty())
                    {
                        return Err(FieldTypeError::InvalidProps(
                            "line_management column label must be a non-empty string".to_string(),
                        ));
                    }

                    let fields =
                        column
                            .get("fields")
                            .and_then(Value::as_array)
                            .ok_or_else(|| {
                                FieldTypeError::InvalidProps(
                                    "line_management column fields must be an array".to_string(),
                                )
                            })?;
                    if enabled && fields.is_empty() {
                        return Err(FieldTypeError::InvalidProps(
                            "enabled line_management columns must contain at least one field"
                                .to_string(),
                        ));
                    }

                    for field in fields {
                        let field = field.as_object().ok_or_else(|| {
                            FieldTypeError::InvalidProps(
                                "line_management fields must be objects".to_string(),
                            )
                        })?;
                        validate_field_uuid(field.get("field_uuid"), "field_uuid")?;
                        if field
                            .get("hidden")
                            .is_some_and(|hidden| !hidden.is_boolean())
                        {
                            return Err(FieldTypeError::InvalidProps(
                                "line_management field hidden must be a boolean".to_string(),
                            ));
                        }
                    }
                }
            }
            None if enabled => {
                return Err(FieldTypeError::MissingRequiredProp(
                    "line_management.columns".to_string(),
                ));
            }
            None => {}
        }

        for field_prop in ["header_field_uuid", "footer_field_uuid"] {
            if let Some(field_uuid) = line_management.get(field_prop) {
                if !field_uuid.is_null() {
                    validate_field_uuid(Some(field_uuid), field_prop)?;
                }
            }
        }

        FieldType::RelationMultiple.validate_default_value_props(props)?;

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

pub fn configured_line_management_field_uuids(
    props: &Value,
) -> Result<Option<Vec<Uuid>>, FieldTypeError> {
    let Some(line_management) = props.get("line_management") else {
        return Ok(None);
    };
    if line_management.is_null() {
        return Ok(None);
    }

    let line_management = line_management.as_object().ok_or_else(|| {
        FieldTypeError::InvalidProps("line_management must be an object".to_string())
    })?;
    let mut field_uuids = Vec::new();

    if let Some(columns) = line_management.get("columns") {
        let columns = columns.as_array().ok_or_else(|| {
            FieldTypeError::InvalidProps("line_management.columns must be an array".to_string())
        })?;
        for column in columns {
            let fields = column
                .get("fields")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    FieldTypeError::InvalidProps(
                        "line_management column fields must be an array".to_string(),
                    )
                })?;
            for field in fields {
                field_uuids.push(parse_field_uuid(field.get("field_uuid"), "field_uuid")?);
            }
        }
    }

    for field_prop in ["header_field_uuid", "footer_field_uuid"] {
        if let Some(field_uuid) = line_management.get(field_prop) {
            if !field_uuid.is_null() {
                field_uuids.push(parse_field_uuid(Some(field_uuid), field_prop)?);
            }
        }
    }

    Ok(Some(field_uuids))
}

fn validate_field_uuid(value: Option<&Value>, prop_name: &str) -> Result<(), FieldTypeError> {
    parse_field_uuid(value, prop_name).map(|_| ())
}

fn parse_field_uuid(value: Option<&Value>, prop_name: &str) -> Result<Uuid, FieldTypeError> {
    value
        .and_then(Value::as_str)
        .and_then(|value| Uuid::parse_str(value).ok())
        .ok_or_else(|| {
            FieldTypeError::InvalidProps(format!(
                "line_management {prop_name} must be a valid UUID"
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn relation_props() -> Value {
        json!({ "table_uuid": "d3937125-dd6d-418c-bc5f-586359bd8142" })
    }

    #[test]
    fn validates_line_management_columns_and_hidden_fields() {
        let props = json!({
            "table_uuid": "d3937125-dd6d-418c-bc5f-586359bd8142",
            "line_management": {
                "enabled": true,
                "hide_column_labels": true,
                "hide_field_labels": true,
                "show_row_numbers": true,
                "columns": [{
                    "label": "Description",
                    "fields": [{
                        "field_uuid": "48265144-5217-4a32-b76e-c68a1eb56651",
                        "hidden": true
                    }]
                }],
                "header_field_uuid": "48265144-5217-4a32-b76e-c68a1eb56651",
                "footer_field_uuid": "48265144-5217-4a32-b76e-c68a1eb56651"
            }
        });

        assert!(RelationMultipleFieldType.validate_props(&props).is_ok());
        assert_eq!(
            configured_line_management_field_uuids(&props).unwrap(),
            Some(vec![
                Uuid::parse_str("48265144-5217-4a32-b76e-c68a1eb56651").unwrap(),
                Uuid::parse_str("48265144-5217-4a32-b76e-c68a1eb56651").unwrap(),
                Uuid::parse_str("48265144-5217-4a32-b76e-c68a1eb56651").unwrap(),
            ])
        );
    }

    #[test]
    fn rejects_invalid_line_management_props() {
        let mut props = relation_props();
        props["line_management"] = json!({
            "enabled": true,
            "columns": [{
                "label": "Description",
                "fields": [{ "field_uuid": "not-a-uuid", "hidden": true }]
            }]
        });
        assert!(RelationMultipleFieldType.validate_props(&props).is_err());

        props["line_management"] = json!({
            "enabled": true,
            "columns": [{
                "label": "Description",
                "fields": [{
                    "field_uuid": "48265144-5217-4a32-b76e-c68a1eb56651",
                    "hidden": "yes"
                }]
            }]
        });
        assert!(RelationMultipleFieldType.validate_props(&props).is_err());

        props["line_management"] = json!({
            "enabled": true,
            "hide_column_labels": "yes",
            "columns": [{
                "label": "Description",
                "fields": [{
                    "field_uuid": "48265144-5217-4a32-b76e-c68a1eb56651"
                }]
            }]
        });
        assert!(RelationMultipleFieldType.validate_props(&props).is_err());

        props["line_management"] = json!({
            "enabled": true,
            "show_row_numbers": "yes",
            "columns": [{
                "label": "Description",
                "fields": [{
                    "field_uuid": "48265144-5217-4a32-b76e-c68a1eb56651"
                }]
            }]
        });
        assert!(RelationMultipleFieldType.validate_props(&props).is_err());

        props["line_management"] = json!({ "enabled": true, "columns": [] });
        assert!(RelationMultipleFieldType.validate_props(&props).is_err());
    }

    #[test]
    fn import_parser_converts_comma_separated_ids_to_an_array() {
        assert_eq!(
            RelationMultipleFieldType
                .parse_import_value("1, 2, 3", &relation_props())
                .unwrap(),
            serde_json::json!([1, 2, 3])
        );
    }


    #[test]
    fn export_formats_relation_ids_as_importable_comma_separated_values() {
        let exported = RelationMultipleFieldType
            .format_export_value(&json!([1, 2, 3]), &relation_props())
            .unwrap();

        assert_eq!(exported, "1, 2, 3");
        assert_eq!(
            RelationMultipleFieldType
                .parse_import_value(&exported, &relation_props())
                .unwrap(),
            json!([1, 2, 3])
        );
    }

    #[test]
    fn relation_multiple_without_line_management_remains_valid() {
        assert!(RelationMultipleFieldType
            .validate_props(&relation_props())
            .is_ok());
    }
}
