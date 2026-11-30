use serde::{Deserialize, Serialize};
use std::str::FromStr;
use uuid::Uuid;

use crate::{
    custom_tables::field_type::FieldType,
    entities::{custom_table_fields, custom_tables},
};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CreateCustomTableRequest {
    pub plural_name: String,
    pub singular_name: String,
    pub symbol: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct UpdateCustomTableRequest {
    pub plural_name: Option<String>,
    pub singular_name: Option<String>,
    pub symbol: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct CustomTableResponse {
    pub uuid: Uuid,
    pub plural_name: String,
    pub singular_name: String,
    pub normalized_name: String,
    pub slug: String,
    pub symbol: String,
    pub custom_fields : Option<Vec<CustomFieldResponse>>,
    pub created_at: chrono::DateTime<chrono::FixedOffset>,
    pub updated_at: chrono::DateTime<chrono::FixedOffset>,
}


impl From<custom_tables::Model> for CustomTableResponse {
    fn from(value: custom_tables::Model) -> Self {
        Self {
            uuid: value.uuid,
            plural_name: value.plural_name,
            singular_name: value.singular_name,
            normalized_name: value.normalized_name,
            slug: value.slug,
            symbol: value.symbol,
            custom_fields: None,
            created_at: value.created_at,
            updated_at: value.updated_at,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CreateCustomFieldRequest {
    pub name: String,
    pub normalized_name: Option<String>,
    #[serde(default)]
    pub field_type: FieldType,
    pub is_unique: Option<bool>,
    pub is_required: Option<bool>,
    pub props: Option<serde_json::Value>,
}

#[derive(Serialize, Clone, Debug)]
pub struct CustomFieldResponse {
    pub uuid: Uuid,
    pub table_uuid: Uuid,
    pub name: String,
    pub normalized_name: String,
    pub field_type: String,
    pub is_unique: bool,
    pub is_required: bool,
    pub props: serde_json::Value,
    pub created_at: chrono::DateTime<chrono::FixedOffset>,
    pub updated_at: chrono::DateTime<chrono::FixedOffset>,
}

impl From<custom_table_fields::Model> for CustomFieldResponse {
    fn from(value: custom_table_fields::Model) -> Self {
        Self {
            uuid: value.uuid,
            table_uuid: value.table_uuid,
            name: value.name,
            normalized_name: value.normalized_name,
            field_type: value.r#type,
            is_unique: value.is_unique,
            is_required: value.is_required,
            props: value.props,
            created_at: value.created_at,
            updated_at: value.updated_at,
        }
    }
}

impl CreateCustomFieldRequest {
    pub fn validate(&self) -> Result<(), crate::custom_tables::field_type::FieldTypeError> {
        let type_value = &self.field_type;
        let props = self.props.as_ref().unwrap_or(&serde_json::Value::Null);

        type_value.before_create(props)
    }
}

impl CustomFieldResponse {
    pub fn validate_against_type(
        &self,
    ) -> Result<(), crate::custom_tables::field_type::FieldTypeError> {
        let field_type = crate::custom_tables::field_type::FieldType::from_str(&self.field_type)
            .map_err(|e| crate::custom_tables::field_type::FieldTypeError::UnsupportedType(e.to_string()))?;

        field_type.validate_props(&self.props)
    }
}
