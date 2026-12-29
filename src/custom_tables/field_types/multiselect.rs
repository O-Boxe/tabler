use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::{FieldType, FieldFilterOperator, FieldTypeError};

#[derive(Debug, Default)]
pub struct MultiSelectFieldType;

pub static MULTISELECT_FIELD_TYPE: MultiSelectFieldType = MultiSelectFieldType;

impl FieldTypeDefinition for MultiSelectFieldType {
    fn name(&self) -> &'static str {
        "multi_select"
    }

    fn parse_import_value(&self, raw: &str, _props: &Value) -> Result<Value, FieldTypeError> {
        Ok(Value::Array(
            split_escaped_values(raw)
                .into_iter()
                .map(|item| Value::String(item.trim().to_string()))
                .filter(|item| !item.as_str().unwrap_or_default().is_empty())
                .collect(),
        ))
    }

    fn format_export_value(&self, value: &Value, _props: &Value) -> Result<String, FieldTypeError> {
        let Some(items) = value.as_array() else {
            if value.is_null() {
                return Ok(String::new());
            }
            return Err(FieldTypeError::InvalidProps("multiselect export value must be an array".to_string()));
        };

        let items = items.iter().map(|item| {
            item.as_str().map(str::to_owned).ok_or_else(|| {
                FieldTypeError::InvalidProps("multiselect values must be strings".to_string())
            })
        }).collect::<Result<Vec<_>, _>>()?;

        Ok(items.iter().map(|item| item.replace('\\', "\\\\").replace(',', "\\,")).collect::<Vec<_>>().join(", "))
    }

    fn validate_props(&self, props: &Value) -> Result<(), FieldTypeError> {
        let options = props.get("options").ok_or_else(|| {
            FieldTypeError::MissingRequiredProp("options".to_string())
        })?;

        if !options.is_array() {
            return Err(FieldTypeError::InvalidProps(
                "multiselect options must be an array".to_string(),
            ));
        }

        for option in options.as_array().unwrap() {
            if !option.is_string() && !option.is_object() {
                return Err(FieldTypeError::InvalidOption(
                    "each multiselect option must be a string or object".to_string(),
                ));
            }
        }

        FieldType::MultiSelect.validate_default_value_props(props)?;

        Ok(())
    }

    fn validate_value(&self, value: &Value, props: &Value) -> Result<(), FieldTypeError> {
        self.validate_props(props)?;

        let values = value.as_array().ok_or_else(|| {
            FieldTypeError::InvalidProps("multiselect value must be an array".to_string())
        })?;

        let options = props.get("options").unwrap();

        for item in values {
            let matches_option = options.as_array().unwrap().iter().any(|option| {
                if let Some(option_value) = option.get("value") {
                    option_value == item
                } else {
                    option == item
                }
            });

            if !matches_option {
                return Err(FieldTypeError::InvalidProps(
                    "one multiselect value is not allowed".to_string(),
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
        let expr = sanitize_sql_field_name(field_name)?;

        match operator {
            FieldFilterOperator::Eq | FieldFilterOperator::Ne => {
                if !expected.is_array() {
                    return Err(FieldTypeError::InvalidProps(format!(
                        "operator {} requires an array value",
                        operator.as_str()
                    )));
                }
                let comparison = if operator == FieldFilterOperator::Eq {
                    "="
                } else {
                    "<>"
                };
                Ok(format!(
                    "{expr} {comparison} {}",
                    jsonb_literal(expected)?
                ))
            }
            FieldFilterOperator::Contains => {
                let values = match expected {
                    Value::Array(values) => values.clone(),
                    value => vec![value.clone()],
                };
                Ok(format!(
                    "{expr} @> {}",
                    jsonb_literal(&Value::Array(values))?
                ))
            }
            FieldFilterOperator::In => {
                let values = expected.as_array().ok_or_else(|| {
                    FieldTypeError::InvalidProps("in filter requires an array".to_string())
                })?;
                let clauses = values
                    .iter()
                    .map(|value| {
                        jsonb_literal(&Value::Array(vec![value.clone()]))
                            .map(|literal| format!("{expr} @> {literal}"))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(if clauses.is_empty() {
                    "FALSE".to_string()
                } else {
                    format!("({})", clauses.join(" OR "))
                })
            }
            _ => Err(FieldTypeError::InvalidProps(format!(
                "operator {} is not supported for multiselect filters",
                operator.as_str()
            ))),
        }
    }

    fn postgres_sql_type(&self, _props: &Value) -> Result<String, FieldTypeError> {
        Ok("JSONB".to_string())
    }
}


fn split_escaped_values(raw: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut current = String::new();
    let mut escaped = false;

    for character in raw.chars() {
        if escaped {
            current.push(character);
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if character == ',' {
            values.push(std::mem::take(&mut current));
        } else {
            current.push(character);
        }
    }

    if escaped {
        current.push('\\');
    }
    values.push(current);
    values
}

fn jsonb_literal(value: &Value) -> Result<String, FieldTypeError> {
    let json = serde_json::to_string(value).map_err(|error| {
        FieldTypeError::InvalidProps(format!("could not serialize multiselect filter: {error}"))
    })?;
    Ok(format!("'{}'::JSONB", json.replace('\'', "''")))
}

fn sanitize_sql_field_name(field_name: &str) -> Result<String, FieldTypeError> {
    let name = field_name.trim();
    if name.is_empty()
        || !name
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
        || name.starts_with(|ch: char| ch.is_ascii_digit())
    {
        return Err(FieldTypeError::InvalidProps(format!(
            "invalid field name '{}'",
            field_name
        )));
    }

    Ok(name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;


    #[test]
    fn multiselect_export_escapes_commas_and_backslashes_for_import() {
        let exported = MultiSelectFieldType
            .format_export_value(&json!(["A, B", "C\\D"]), &json!({"options": []}))
            .unwrap();

        assert_eq!(exported, "A\\, B, C\\\\D");
        assert_eq!(
            MultiSelectFieldType
                .parse_import_value(&exported, &Value::Null)
                .unwrap(),
            json!(["A, B", "C\\D"])
        );
    }

    #[test]
    fn contains_filter_uses_jsonb_array_containment() {
        assert_eq!(
            MultiSelectFieldType
                .build_sql_filter(
                    "categories",
                    FieldFilterOperator::Contains,
                    &json!("books")
                )
                .unwrap(),
            "categories @> '[\"books\"]'::JSONB"
        );
    }
}
