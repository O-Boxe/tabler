use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::{FieldType, FieldFilterOperator, FieldTypeError};

#[derive(Debug, Default)]
pub struct BooleanFieldType;

pub static BOOLEAN_FIELD_TYPE: BooleanFieldType = BooleanFieldType;

use super::{FieldTransformationDefinition, TransformationArgumentDefinition};
fn parse_args(input: &str) -> Result<Vec<String>, FieldTypeError> { super::parse_transformation_args(input) }
impl FieldTypeDefinition for BooleanFieldType {
    fn supported_transformations(&self) -> Vec<FieldTransformationDefinition> {
        vec![FieldTransformationDefinition { name: "bool-to-text", label: "Booléen vers texte", description: "Remplace true et false par deux libellés.", arguments: vec![TransformationArgumentDefinition { name: "true_text", label: "Texte si vrai", required: true, options: vec![] }, TransformationArgumentDefinition { name: "false_text", label: "Texte si faux", required: true, options: vec![] }] }]
    }
    fn apply_transformation(&self, value: Value, expression: &str) -> Result<Value, FieldTypeError> {
        if value.is_null() { return Ok(value); }
        let (name, raw) = expression.split_once(':').unwrap_or((expression, ""));
        if name.trim() != "bool-to-text" { return Err(FieldTypeError::InvalidProps(format!("transformation '{}' inconnue pour boolean", name))); }
        let args = parse_args(raw)?;
        let yes = args.first().ok_or_else(|| FieldTypeError::InvalidProps("bool-to-text attend le texte true".into()))?;
        let no = args.get(1).ok_or_else(|| FieldTypeError::InvalidProps("bool-to-text attend le texte false".into()))?;
        let flag = value.as_bool().ok_or_else(|| FieldTypeError::InvalidProps("bool-to-text attend un booléen".into()))?;
        Ok(Value::String(if flag { yes.clone() } else { no.clone() }))
    }
    fn name(&self) -> &'static str {
        "boolean"
    }

    fn parse_import_value(&self, raw: &str, _props: &Value) -> Result<Value, FieldTypeError> {
        match raw.trim().to_ascii_lowercase().as_str() { "true" | "1" | "yes" | "oui" => Ok(Value::Bool(true)), "false" | "0" | "no" | "non" => Ok(Value::Bool(false)), _ => Err(FieldTypeError::InvalidProps(format!("'{}' is not a valid boolean", raw))) }
    }

    fn validate_props(&self, props: &Value) -> Result<(), FieldTypeError> {
        FieldType::Boolean.validate_default_value_props(props)?;

        Ok(())
    }

    fn validate_value(&self, value: &Value, _props: &Value) -> Result<(), FieldTypeError> {
        if !value.is_boolean() {
            return Err(FieldTypeError::InvalidProps(
                "boolean value must be a boolean".to_string(),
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
        let value = expected.as_bool().ok_or_else(|| {
            FieldTypeError::InvalidProps(format!(
                "operator {} requires a boolean value",
                operator.as_str()
            ))
        })?;
        let literal = if value { "TRUE" } else { "FALSE" };

        match operator {
            FieldFilterOperator::Eq => Ok(format!("{expr} = {literal}")),
            FieldFilterOperator::Ne => Ok(format!("{expr} <> {literal}")),
            FieldFilterOperator::In => {
                let values = expected.as_array().ok_or_else(|| {
                    FieldTypeError::InvalidProps("in filter requires an array".to_string())
                })?;
                let items = values
                    .iter()
                    .map(|item| item.as_bool().map(|flag| if flag { "TRUE" } else { "FALSE" }).ok_or_else(|| FieldTypeError::InvalidProps("in filter array must contain booleans".to_string())))
                    .collect::<Result<Vec<_>, FieldTypeError>>()?;
                Ok(format!("{expr} IN ({})", items.join(", ")))
            }
            _ => Err(FieldTypeError::InvalidProps(format!(
                "operator {} is not supported for boolean filters",
                operator.as_str()
            ))),
        }
    }

    fn matches_filter(
        &self,
        value: &Value,
        operator: FieldFilterOperator,
        expected: &Value,
    ) -> Result<bool, FieldTypeError> {
        match operator {
            FieldFilterOperator::Eq => Ok(value == expected),
            FieldFilterOperator::Ne => Ok(value != expected),
            _ => Err(FieldTypeError::InvalidProps(format!(
                "operator {} is not supported for boolean filters",
                operator.as_str()
            ))),
        }
    }

    fn postgres_sql_type(&self, _props: &Value) -> Result<String, FieldTypeError> {
        Ok("BOOLEAN".to_string())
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
