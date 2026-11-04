use serde_json::Value;

use super::FieldTypeDefinition;
use crate::custom_tables::field_type::FieldTypeError;

#[derive(Debug, Default)]
pub struct SelectFieldType;

pub static SELECT_FIELD_TYPE: SelectFieldType = SelectFieldType;

impl FieldTypeDefinition for SelectFieldType {
    fn name(&self) -> &'static str {
        "select"
    }

    fn validate_props(&self, props: &Value) -> Result<(), FieldTypeError> {
        let options = props.get("options").ok_or_else(|| {
            FieldTypeError::MissingRequiredProp("options".to_string())
        })?;

        if !options.is_array() {
            return Err(FieldTypeError::InvalidProps(
                "select options must be an array".to_string(),
            ));
        }

        for option in options.as_array().unwrap() {
            if !option.is_string() && !option.is_object() {
                return Err(FieldTypeError::InvalidOption(
                    "each select option must be a string or object".to_string(),
                ));
            }
        }

        Ok(())
    }

    fn validate_value(&self, value: &Value, props: &Value) -> Result<(), FieldTypeError> {
        self.validate_props(props)?;

        let options = props.get("options").unwrap();
        let matches_option = options.as_array().unwrap().iter().any(|option| {
            if let Some(option_value) = option.get("value") {
                option_value == value
            } else {
                option == value
            }
        });

        if !matches_option {
            return Err(FieldTypeError::InvalidProps(
                "value is not present in the allowed select options".to_string(),
            ));
        }

        Ok(())
    }
}
