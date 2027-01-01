use serde::{Deserialize, Serialize};
use std::str::FromStr;
use uuid::Uuid;

use crate::{
    custom_tables::field_type::FieldType,
    entities::{custom_table_fields, custom_table_views, custom_tables},
};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CreateCustomTableViewRequest {
    pub name: String,
    pub layout: serde_json::Value,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct UpdateCustomTableViewRequest {
    pub name: Option<String>,
    pub layout: Option<serde_json::Value>,
}

#[derive(Serialize, Clone, Debug)]
pub struct CustomTableViewResponse {
    pub uuid: Uuid,
    pub table_uuid: Uuid,
    pub name: String,
    pub layout: serde_json::Value,
    pub created_at: chrono::DateTime<chrono::FixedOffset>,
    pub updated_at: chrono::DateTime<chrono::FixedOffset>,
}

impl From<custom_table_views::Model> for CustomTableViewResponse {
    fn from(value: custom_table_views::Model) -> Self {
        Self {
            uuid: value.uuid,
            table_uuid: value.table_uuid,
            name: value.name,
            layout: value.layout,
            created_at: value.created_at,
            updated_at: value.updated_at,
        }
    }
}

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

#[derive(Clone, Debug)]
pub struct UpdateCustomTableRelationMetadataRequest {
    pub relation_display_fields: Option<Vec<Vec<Uuid>>>,
    pub relation_filter_fields: Option<Vec<Uuid>>,
}

impl<'de> Deserialize<'de> for UpdateCustomTableRelationMetadataRequest {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct RequiredRelationMetadata {
            relation_display_fields: serde_json::Value,
            relation_filter_fields: serde_json::Value,
        }

        fn parse_nullable<T, E>(value: serde_json::Value) -> Result<Option<T>, E>
        where
            T: serde::de::DeserializeOwned,
            E: serde::de::Error,
        {
            if value.is_null() {
                Ok(None)
            } else {
                serde_json::from_value(value).map(Some).map_err(E::custom)
            }
        }

        let value = RequiredRelationMetadata::deserialize(deserializer)?;
        Ok(Self {
            relation_display_fields: parse_nullable(value.relation_display_fields)?,
            relation_filter_fields: parse_nullable(value.relation_filter_fields)?,
        })
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct CustomTableResponse {
    pub uuid: Uuid,
    pub plural_name: String,
    pub singular_name: String,
    pub normalized_name: String,
    pub slug: String,
    pub symbol: String,
    pub relation_display_fields: Option<serde_json::Value>,
    pub relation_filter_fields: Option<serde_json::Value>,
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
            relation_display_fields: value.relation_display_fields,
            relation_filter_fields: value.relation_filter_fields,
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
    pub transformations: Vec<crate::custom_tables::transformations::FieldTransformationDefinition>,
    pub created_at: chrono::DateTime<chrono::FixedOffset>,
    pub updated_at: chrono::DateTime<chrono::FixedOffset>,
}

impl From<custom_table_fields::Model> for CustomFieldResponse {
    fn from(value: custom_table_fields::Model) -> Self {
        let transformations = FieldType::from_str(&value.r#type)
            .map(|field_type| field_type.supported_transformations())
            .unwrap_or_default();
        Self {
            uuid: value.uuid,
            table_uuid: value.table_uuid,
            name: value.name,
            normalized_name: value.normalized_name,
            field_type: value.r#type,
            is_unique: value.is_unique,
            is_required: value.is_required,
            props: value.props,
            transformations,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relation_metadata_request_accepts_field_groups_and_null() {
        let payload: UpdateCustomTableRelationMetadataRequest =
            serde_json::from_value(serde_json::json!({
                "relation_display_fields": [
                    ["63d8b63d-23fa-46d4-bb29-d4ca945a3e48", "7f652d61-54bf-430b-976c-aa3caecc2274"],
                    ["cbca8c5a-ddee-4f89-9d36-2a1085544319"]
                ],
                "relation_filter_fields": null
            }))
            .unwrap();

        assert_eq!(
            payload.relation_display_fields.unwrap().len(),
            2
        );
        assert_eq!(payload.relation_filter_fields, None);
    }

    #[test]
    fn relation_metadata_request_requires_both_properties() {
        assert!(serde_json::from_value::<UpdateCustomTableRelationMetadataRequest>(
            serde_json::json!({ "relation_display_fields": null })
        )
        .is_err());
    }
}
