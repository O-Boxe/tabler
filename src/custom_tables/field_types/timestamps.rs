use chrono::{SecondsFormat, Utc};
use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::FieldTypeError;

#[derive(Debug, Default)]
pub struct CreatedAtFieldType;

#[derive(Debug, Default)]
pub struct UpdatedAtFieldType;

impl FieldTypeDefinition for CreatedAtFieldType {
    fn name(&self) -> &'static str {
        "created_at"
    }

    fn validate_props(&self, _props: &Value) -> Result<(), FieldTypeError> {
        Ok(())
    }

    fn validate_value(&self, value: &Value, _props: &Value) -> Result<(), FieldTypeError> {
        validate_timestamp(value)
    }

    fn postgres_sql_type(&self, _props: &Value) -> Result<String, FieldTypeError> {
        Ok("TIMESTAMPTZ".to_string())
    }

    fn postgres_sql_default(&self, _props: &Value) -> Result<Option<String>, FieldTypeError> {
        Ok(Some("CURRENT_TIMESTAMP".to_string()))
    }

    fn before_record_create(
        &self,
        _value: Option<&Value>,
        _props: &Value,
    ) -> Result<Option<Value>, FieldTypeError> {
        Ok(None)
    }

    fn before_record_update(
        &self,
        previous: Option<&Value>,
        _next: Option<&Value>,
        _props: &Value,
    ) -> Result<Option<Value>, FieldTypeError> {
        Ok(previous.cloned())
    }
}

impl FieldTypeDefinition for UpdatedAtFieldType {
    fn name(&self) -> &'static str {
        "updated_at"
    }

    fn validate_props(&self, _props: &Value) -> Result<(), FieldTypeError> {
        Ok(())
    }

    fn validate_value(&self, value: &Value, _props: &Value) -> Result<(), FieldTypeError> {
        validate_timestamp(value)
    }

    fn postgres_sql_type(&self, _props: &Value) -> Result<String, FieldTypeError> {
        Ok("TIMESTAMPTZ".to_string())
    }

    fn postgres_sql_default(&self, _props: &Value) -> Result<Option<String>, FieldTypeError> {
        Ok(Some("CURRENT_TIMESTAMP".to_string()))
    }

    fn before_record_create(
        &self,
        _value: Option<&Value>,
        _props: &Value,
    ) -> Result<Option<Value>, FieldTypeError> {
        Ok(None)
    }

    fn before_record_update(
        &self,
        _previous: Option<&Value>,
        _next: Option<&Value>,
        _props: &Value,
    ) -> Result<Option<Value>, FieldTypeError> {
        Ok(Some(Value::String(
            Utc::now().to_rfc3339_opts(SecondsFormat::Micros, true),
        )))
    }
}

fn validate_timestamp(value: &Value) -> Result<(), FieldTypeError> {
    let text = value.as_str().ok_or_else(|| {
        FieldTypeError::InvalidProps("timestamp value must be an RFC3339 string".to_string())
    })?;
    chrono::DateTime::parse_from_rfc3339(text)
        .or_else(|_| chrono::DateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S%.f%#z"))
        .map(|_| ())
        .map_err(|_| {
            FieldTypeError::InvalidProps("timestamp value must be an RFC3339 string".to_string())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamp_fields_use_database_defaults() {
        assert_eq!(
            CreatedAtFieldType
                .postgres_sql_default(&Value::Null)
                .unwrap()
                .as_deref(),
            Some("CURRENT_TIMESTAMP")
        );
        assert_eq!(
            UpdatedAtFieldType
                .postgres_sql_default(&Value::Null)
                .unwrap()
                .as_deref(),
            Some("CURRENT_TIMESTAMP")
        );
    }

    #[test]
    fn updated_at_is_refreshed_before_every_update() {
        let updated = UpdatedAtFieldType
            .before_record_update(None, None, &Value::Null)
            .unwrap()
            .unwrap();
        validate_timestamp(&updated).unwrap();
    }

    #[test]
    fn timestamp_fields_accept_postgres_text_values() {
        validate_timestamp(&Value::String("2025-01-02 03:04:05.123456+00".to_string())).unwrap();
    }
}
