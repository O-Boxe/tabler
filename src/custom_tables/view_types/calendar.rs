use serde_json::Value;
use crate::{entities::custom_table_fields, error::AppError};
use super::{validate_object, validate_optional_field};
use crate::custom_tables::field_type::FieldType;

pub fn validate_props(config: &Value, fields: &[custom_table_fields::Model]) -> Result<(), AppError> {
    validate_object(config, "calendar")?;
    validate_optional_field(config, "date_field", &[FieldType::Date, FieldType::DateTime], fields)?;
    Ok(())
}
