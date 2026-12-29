use serde_json::Value;
use crate::{entities::custom_table_fields, error::AppError};
use super::validate_object;

pub fn validate_props(config: &Value, _fields: &[custom_table_fields::Model]) -> Result<(), AppError> {
    validate_object(config, "database-table")
}
