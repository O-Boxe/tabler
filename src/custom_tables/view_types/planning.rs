use serde_json::Value;
use crate::{entities::custom_table_fields, error::AppError};
use super::{validate_object, validate_optional_field};
use crate::custom_tables::field_type::FieldType;

pub fn validate_props(config: &Value, fields: &[custom_table_fields::Model]) -> Result<(), AppError> {
    validate_object(config, "planning")?;
    validate_optional_field(config, "start_field", &[FieldType::DateTime], fields)?;
    validate_optional_field(config, "end_field", &[FieldType::DateTime], fields)?;
    if let (Some(start), Some(end)) = (config.get("start_field"), config.get("end_field")) {
        if start == end {
            return Err(AppError::Validation("planning start_field and end_field must be different".into()));
        }
    }
    Ok(())
}
