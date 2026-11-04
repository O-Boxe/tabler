use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::FieldTypeError;

#[derive(Debug, Default)]
pub struct MultiSelectFieldType;

pub static MULTISELECT_FIELD_TYPE: MultiSelectFieldType = MultiSelectFieldType;

impl FieldTypeDefinition for MultiSelectFieldType {
    fn name(&self) -> &'static str {
        "multiselect"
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

    fn postgres_sql_type(&self, _props: &Value) -> Result<String, FieldTypeError> {
        Ok("JSONB".to_string())
    }
}
