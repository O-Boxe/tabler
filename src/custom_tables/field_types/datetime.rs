use chrono::{DateTime, Local, NaiveDateTime, TimeZone};
use serde_json::Value;

use super::{FieldTypeDefinition, FieldTransformationDefinition, TransformationArgumentDefinition};
use crate::custom_tables::field_type::{FieldFilterOperator, FieldType, FieldTypeError};

#[derive(Debug, Default)]
pub struct DateTimeFieldType;

pub static DATETIME_FIELD_TYPE: DateTimeFieldType = DateTimeFieldType;

impl FieldTypeDefinition for DateTimeFieldType {
    fn supported_transformations(&self) -> Vec<FieldTransformationDefinition> {
        vec![FieldTransformationDefinition { name: "date-format", label: "Format de date", description: "Formate une date et heure.", arguments: vec![TransformationArgumentDefinition { name: "format", label: "Format", required: true, options: vec![super::TransformationArgumentOption { label: "31/12/2027", value: "dd/mm/yyyy" }, super::TransformationArgumentOption { label: "2027-12-31", value: "yyyy-mm-dd" }, super::TransformationArgumentOption { label: "31-12-2027", value: "dd-mm-yyyy" }, super::TransformationArgumentOption { label: "12/31/2027", value: "mm/dd/yyyy" }] }] }]
    }
    fn apply_transformation(&self, value: Value, expression: &str) -> Result<Value, FieldTypeError> {
        if value.is_null() { return Ok(value); }
        let (name, format) = expression.split_once(':').unwrap_or((expression, ""));
        if name.trim() != "date-format" || format.trim().is_empty() { return Err(FieldTypeError::InvalidProps("date-format attend un format".into())); }
        let raw = value.as_str().ok_or_else(|| FieldTypeError::InvalidProps("date-format attend une date texte".into()))?;
        let fmt = super::date::chrono_format(format.trim());
        if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(raw) { return Ok(Value::String(dt.format(&fmt).to_string())); }
        if let Ok(dt) = NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S") { return Ok(Value::String(dt.format(&fmt).to_string())); }
        Err(FieldTypeError::InvalidProps(format!("date/heure invalide: {raw}")))
    }
    fn name(&self) -> &'static str {
        "date_time"
    }

    fn parse_import_value(&self, raw: &str, _props: &Value) -> Result<Value, FieldTypeError> {
        normalize_datetime(raw).map(Value::String)
    }

    fn validate_props(&self, props: &Value) -> Result<(), FieldTypeError> {
        FieldType::DateTime.validate_default_value_props(props)?;

        Ok(())
    }

    fn validate_value(&self, value: &Value, _props: &Value) -> Result<(), FieldTypeError> {
        let text = value.as_str().ok_or_else(|| {
            FieldTypeError::InvalidProps("datetime value must be a string".to_string())
        })?;

        normalize_datetime(text).map(|_| ())
    }

    fn before_record_create(
        &self,
        value: Option<&Value>,
        _props: &Value,
    ) -> Result<Option<Value>, FieldTypeError> {
        value
            .map(|value| {
                let text = value.as_str().ok_or_else(|| {
                    FieldTypeError::InvalidProps("datetime value must be a string".to_string())
                })?;
                normalize_datetime(text).map(Value::String)
            })
            .transpose()
    }

    fn before_record_update(
        &self,
        _previous: Option<&Value>,
        next: Option<&Value>,
        _props: &Value,
    ) -> Result<Option<Value>, FieldTypeError> {
        next.map(|value| {
            let text = value.as_str().ok_or_else(|| {
                FieldTypeError::InvalidProps("datetime value must be a string".to_string())
            })?;
            normalize_datetime(text).map(Value::String)
        })
        .transpose()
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
        let normalized = normalize_datetime(value)?;
        let literal = format!("'{}'", escape_sql_string(&normalized));

        match operator {
            FieldFilterOperator::Eq => Ok(format!("{expr} = {literal}")),
            FieldFilterOperator::Ne => Ok(format!("{expr} <> {literal}")),
            FieldFilterOperator::Gt => Ok(format!("{expr} > {literal}")),
            FieldFilterOperator::Gte => Ok(format!("{expr} >= {literal}")),
            FieldFilterOperator::Lt => Ok(format!("{expr} < {literal}")),
            FieldFilterOperator::Lte => Ok(format!("{expr} <= {literal}")),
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
                "operator {} is not supported for datetime filters",
                operator.as_str()
            ))),
        }
    }

    fn postgres_sql_type(&self, _props: &Value) -> Result<String, FieldTypeError> {
        Ok("TIMESTAMPTZ".to_string())
    }
}

/// Normalizes timezone-less datetime values using the Rust server's local timezone.
fn normalize_datetime(value: &str) -> Result<String, FieldTypeError> {
    let value = value.trim();

    if let Ok(datetime) = DateTime::parse_from_rfc3339(value) {
        return Ok(datetime.to_rfc3339());
    }

    let formats = [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M",
    ];

    let naive = formats
        .iter()
        .find_map(|format| NaiveDateTime::parse_from_str(value, format).ok())
        .ok_or_else(|| FieldTypeError::InvalidProps(
            "datetime value must be RFC3339 or a valid local datetime".to_string(),
        ))?;

    let local = Local
        .from_local_datetime(&naive)
        .single()
        .or_else(|| Local.from_local_datetime(&naive).earliest())
        .ok_or_else(|| FieldTypeError::InvalidProps(
            "datetime value does not exist in the server timezone".to_string(),
        ))?;

    Ok(local.to_rfc3339())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_rfc3339_datetime() {
        assert_eq!(
            normalize_datetime("2025-01-02T03:04:05+02:00").unwrap(),
            "2025-01-02T03:04:05+02:00"
        );
    }

    #[test]
    fn accepts_timezone_less_datetime_using_server_timezone() {
        let normalized = normalize_datetime("2025-01-02T03:04").unwrap();
        let parsed = DateTime::parse_from_rfc3339(&normalized).unwrap();
        let naive = NaiveDateTime::parse_from_str("2025-01-02T03:04", "%Y-%m-%dT%H:%M").unwrap();
        let expected = Local.from_local_datetime(&naive).single()
            .or_else(|| Local.from_local_datetime(&naive).earliest()).unwrap();
        assert_eq!(parsed.timestamp(), expected.timestamp());
    }

    #[test]
    fn accepts_space_separator_and_seconds() {
        assert!(normalize_datetime("2025-01-02 03:04:05").is_ok());
    }

    #[test]
    fn rejects_invalid_datetime() {
        assert!(normalize_datetime("not a date").is_err());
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
