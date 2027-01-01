use serde_json::Value;

use super::{number::NumberFieldType, FieldTypeDefinition, FieldTransformationDefinition, TransformationArgumentDefinition};
use crate::custom_tables::field_type::{FieldFilterOperator, FieldTypeError};

#[derive(Debug, Default)]
pub struct IdFieldType;

impl FieldTypeDefinition for IdFieldType {
    fn supported_transformations(&self) -> Vec<FieldTransformationDefinition> {
        vec![FieldTransformationDefinition { name: "number-format", label: "Format numérique", description: "Affiche un identifiant avec un nombre fixe de décimales.", arguments: vec![TransformationArgumentDefinition { name: "decimals", label: "Décimales", required: true, options: vec![] }] }]
    }
    fn apply_transformation(&self, value: Value, expression: &str) -> Result<Value, FieldTypeError> {
        if value.is_null() { return Ok(value); }
        let (name, raw) = expression.split_once(':').unwrap_or((expression, ""));
        if name.trim() != "number-format" { return Err(FieldTypeError::InvalidProps(format!("transformation '{}' inconnue pour id", name))); }
        let decimals: usize = raw.trim().parse().map_err(|_| FieldTypeError::InvalidProps("number-format attend le nombre de décimales".into()))?;
        if decimals > 12 { return Err(FieldTypeError::InvalidProps("maximum 12 décimales".into())); }
        let number = value.as_f64().ok_or_else(|| FieldTypeError::InvalidProps("number-format attend un nombre".into()))?;
        Ok(Value::String(format!("{number:.decimals$}")))
    }
    fn name(&self) -> &'static str {
        "id"
    }

    fn parse_import_value(&self, raw: &str, _props: &Value) -> Result<Value, FieldTypeError> {
        raw.trim()
            .parse::<i64>()
            .ok()
            .filter(|id| *id > 0)
            .map(Value::from)
            .ok_or_else(|| FieldTypeError::InvalidProps(format!("'{}' is not a valid positive ID", raw)))
    }

    fn validate_props(&self, _props: &Value) -> Result<(), FieldTypeError> {
        Ok(())
    }

    fn validate_value(&self, value: &Value, _props: &Value) -> Result<(), FieldTypeError> {
        if value.as_i64().is_some_and(|id| id > 0) {
            Ok(())
        } else {
            Err(FieldTypeError::InvalidProps(
                "id value must be a positive integer".to_string(),
            ))
        }
    }

    fn build_sql_filter(
        &self,
        field_name: &str,
        operator: FieldFilterOperator,
        expected: &Value,
    ) -> Result<String, FieldTypeError> {
        let expr = sanitize_sql_field_name(field_name)?;
        match operator {
            FieldFilterOperator::Eq
            | FieldFilterOperator::Ne
            | FieldFilterOperator::Gt
            | FieldFilterOperator::Gte
            | FieldFilterOperator::Lt
            | FieldFilterOperator::Lte => {
                let id = expected.as_i64().ok_or_else(|| {
                    FieldTypeError::InvalidProps("id filter requires an integer value".to_string())
                })?;
                let comparison = match operator {
                    FieldFilterOperator::Eq => "=",
                    FieldFilterOperator::Ne => "<>",
                    FieldFilterOperator::Gt => ">",
                    FieldFilterOperator::Gte => ">=",
                    FieldFilterOperator::Lt => "<",
                    FieldFilterOperator::Lte => "<=",
                    _ => unreachable!(),
                };
                Ok(format!("{expr} {comparison} {id}"))
            }
            FieldFilterOperator::In => {
                let values = expected.as_array().ok_or_else(|| {
                    FieldTypeError::InvalidProps("in filter requires an array".to_string())
                })?;
                let items = values
                    .iter()
                    .map(|value| {
                        value.as_i64().map(|id| id.to_string()).ok_or_else(|| {
                            FieldTypeError::InvalidProps(
                                "id in filter values must be integers".to_string(),
                            )
                        })
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(if items.is_empty() {
                    "FALSE".to_string()
                } else {
                    format!("{expr} IN ({})", items.join(", "))
                })
            }
            FieldFilterOperator::Contains
            | FieldFilterOperator::StartsWith
            | FieldFilterOperator::EndsWith => {
                let value = filter_text_value(expected).ok_or_else(|| {
                    FieldTypeError::InvalidProps(format!(
                        "operator {} requires a string or integer value",
                        operator.as_str()
                    ))
                })?;
                let escaped = value.replace("'", "''").to_ascii_lowercase();
                let pattern = match operator {
                    FieldFilterOperator::Contains => format!("%{escaped}%"),
                    FieldFilterOperator::StartsWith => format!("{escaped}%"),
                    FieldFilterOperator::EndsWith => format!("%{escaped}"),
                    _ => unreachable!(),
                };
                Ok(format!(
                    "LOWER(CAST({expr} AS TEXT)) LIKE '{pattern}'"
                ))
            }
        }
    }

    fn matches_filter(
        &self,
        value: &Value,
        operator: FieldFilterOperator,
        expected: &Value,
    ) -> Result<bool, FieldTypeError> {
        NumberFieldType.matches_filter(value, operator, expected)
    }

    fn postgres_sql_type(&self, _props: &Value) -> Result<String, FieldTypeError> {
        Ok("BIGINT".to_string())
    }
}

fn filter_text_value(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::to_string)
        .or_else(|| value.as_i64().map(|id| id.to_string()))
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
    fn import_parser_accepts_existing_positive_ids() {
        assert_eq!(IdFieldType.parse_import_value("42", &Value::Null).unwrap(), json!(42));
        assert!(IdFieldType.parse_import_value("0", &Value::Null).is_err());
        assert!(IdFieldType.parse_import_value("abc", &Value::Null).is_err());
    }

    #[test]
    fn id_filters_support_numeric_and_text_matching_operators() {
        assert_eq!(
            IdFieldType
                .build_sql_filter("id", FieldFilterOperator::Gte, &json!(12))
                .unwrap(),
            "id >= 12"
        );
        assert_eq!(
            IdFieldType
                .build_sql_filter("id", FieldFilterOperator::Contains, &json!("2"))
                .unwrap(),
            "LOWER(CAST(id AS TEXT)) LIKE '%2%'"
        );
        assert_eq!(
            IdFieldType
                .build_sql_filter("id", FieldFilterOperator::StartsWith, &json!(12))
                .unwrap(),
            "LOWER(CAST(id AS TEXT)) LIKE '12%'"
        );
        assert_eq!(
            IdFieldType
                .build_sql_filter("id", FieldFilterOperator::EndsWith, &json!("3"))
                .unwrap(),
            "LOWER(CAST(id AS TEXT)) LIKE '%3'"
        );
    }
}
