use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::FieldTypeError;

#[derive(Debug, Default)]
pub struct RelationFieldType;

pub static RELATION_FIELD_TYPE: RelationFieldType = RelationFieldType;

impl FieldTypeDefinition for RelationFieldType {
    fn name(&self) -> &'static str {
        "relation"
    }

    fn validate_props(&self, props: &Value) -> Result<(), FieldTypeError> {
        let table_uuid = props.get("table_uuid").ok_or_else(|| {
            FieldTypeError::MissingRequiredProp("table_uuid".to_string())
        })?;

        if !table_uuid.is_string() {
            return Err(FieldTypeError::InvalidProps(
                "relation table_uuid must be a string".to_string(),
            ));
        }

        Ok(())
    }

    fn validate_value(&self, value: &Value, props: &Value) -> Result<(), FieldTypeError> {
        self.validate_props(props)?;

        if !value.is_string() && !value.is_number() && !value.is_null() {
            return Err(FieldTypeError::InvalidProps(
                "relation value must be a string, a number, or null".to_string(),
            ));
        }

        Ok(())
    }
}
