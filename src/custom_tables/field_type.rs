use std::str::FromStr;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::custom_tables::field_types::{
    definition_for, ensure_default_registry, get_field_definition,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldFilterOperator {
    Eq,
    Ne,
    Gt,
    Gte,
    Lt,
    Lte,
    Contains,
    StartsWith,
    EndsWith,
    In,
}

impl FieldFilterOperator {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Eq => "eq",
            Self::Ne => "ne",
            Self::Gt => "gt",
            Self::Gte => "gte",
            Self::Lt => "lt",
            Self::Lte => "lte",
            Self::Contains => "contains",
            Self::StartsWith => "starts_with",
            Self::EndsWith => "ends_with",
            Self::In => "in",
        }
    }
}

impl FromStr for FieldFilterOperator {
    type Err = FieldTypeError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "eq" | "equal" => Ok(Self::Eq),
            "ne" | "not_equal" | "not-equal" => Ok(Self::Ne),
            "gt" | "greater_than" => Ok(Self::Gt),
            "gte" | "greater_than_or_equal" | "greater-than-or-equal" => Ok(Self::Gte),
            "lt" | "less_than" => Ok(Self::Lt),
            "lte" | "less_than_or_equal" | "less-than-or-equal" => Ok(Self::Lte),
            "contains" => Ok(Self::Contains),
            "starts_with" | "startswith" => Ok(Self::StartsWith),
            "ends_with" | "endswith" => Ok(Self::EndsWith),
            "in" => Ok(Self::In),
            _ => Err(FieldTypeError::UnsupportedType(format!(
                "unsupported filter operator: {value}"
            ))),
        }
    }
}

impl std::fmt::Display for FieldFilterOperator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldType {
    Text,
    Number,
    Decimal,
    Boolean,
    Date,
    DateTime,
    CreatedAt,
    UpdatedAt,
    Calculation,
    Select,
    MultiSelect,
    Json,
    Relation,
    RelationMultiple,
    Uuid,
    Id,
    Role,
}

impl Default for FieldType {
    fn default() -> Self {
        Self::Text
    }
}

#[allow(dead_code)]
pub enum FieldLifecycleEvent {
    BeforeCreate,
    AfterCreate,
    BeforeUpdate,
    AfterUpdate,
    BeforeDelete,
    AfterDelete,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct FieldTypeRegistry;

impl FieldTypeRegistry {
    pub fn all() -> &'static [FieldType] {
        use crate::custom_tables::field_types::all_field_types;
        all_field_types()
    }

    pub fn contains(name: &str) -> bool {
        Self::resolve(name).is_ok()
    }

    pub fn resolve(name: &str) -> Result<FieldType, FieldTypeError> {
        let normalized = name.trim().to_ascii_lowercase();
        ensure_default_registry();

        if get_field_definition(&normalized).is_some() {
            match normalized.as_str() {
                "text" => Ok(FieldType::Text),
                "number" => Ok(FieldType::Number),
                "decimal" => Ok(FieldType::Decimal),
                "boolean" => Ok(FieldType::Boolean),
                "date" => Ok(FieldType::Date),
                "date_time" => Ok(FieldType::DateTime),
                "created_at" => Ok(FieldType::CreatedAt),
                "updated_at" => Ok(FieldType::UpdatedAt),
                "calculation" => Ok(FieldType::Calculation),
                "select" => Ok(FieldType::Select),
                "multi_select" => Ok(FieldType::MultiSelect),
                "json" => Ok(FieldType::Json),
                "relation" => Ok(FieldType::Relation),
                "relation_multiple" => Ok(FieldType::RelationMultiple),
                "uuid" => Ok(FieldType::Uuid),
                "id" => Ok(FieldType::Id),
                "role" => Ok(FieldType::Role),
                _ => Err(FieldTypeError::UnsupportedType(name.to_string())),
            }
        } else {
            Err(FieldTypeError::UnsupportedType(name.to_string()))
        }
    }

    pub fn validate(name: &str, props: &Value) -> Result<(), FieldTypeError> {
        let field_type = Self::resolve(name)?;
        field_type.validate_props(props)
    }

    pub fn validate_value(
        name: &str,
        value: &Value,
        props: &Value,
    ) -> Result<(), FieldTypeError> {
        let field_type = Self::resolve(name)?;
        field_type.validate_value(value, props)
    }

    pub fn run_hook(
        name: &str,
        event: FieldLifecycleEvent,
        old_props: Option<&Value>,
        new_props: &Value,
    ) -> Result<(), FieldTypeError> {
        let field_type = Self::resolve(name)?;
        let definition = definition_for(field_type);

        match event {
            FieldLifecycleEvent::BeforeCreate => definition.before_create(new_props),
            FieldLifecycleEvent::AfterCreate => definition.after_create(new_props),
            FieldLifecycleEvent::BeforeUpdate => {
                let old_props = old_props.unwrap_or(&Value::Null);
                definition.before_update(old_props, new_props)
            }
            FieldLifecycleEvent::AfterUpdate => {
                let old_props = old_props.unwrap_or(&Value::Null);
                definition.after_update(old_props, new_props)
            }
            FieldLifecycleEvent::BeforeDelete => definition.before_delete(new_props),
            FieldLifecycleEvent::AfterDelete => definition.after_delete(new_props),
        }
    }
}

impl FieldType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Number => "number",
            Self::Decimal => "decimal",
            Self::Boolean => "boolean",
            Self::Date => "date",
            Self::DateTime => "date_time",
            Self::CreatedAt => "created_at",
            Self::UpdatedAt => "updated_at",
            Self::Calculation => "calculation",
            Self::Select => "select",
            Self::MultiSelect => "multi_select",
            Self::Json => "json",
            Self::Relation => "relation",
            Self::RelationMultiple => "relation_multiple",
            Self::Uuid => "uuid",
            Self::Id => "id",
            Self::Role => "role",
        }
    }

    pub fn postgres_sql_type(&self, props: &Value) -> Result<String, FieldTypeError> {
        definition_for(*self).postgres_sql_type(props)
    }

    pub fn postgres_sql_default(&self, props: &Value) -> Result<Option<String>, FieldTypeError> {
        definition_for(*self).postgres_sql_default(props)
    }

    pub fn supported_filters(&self) -> &'static [FieldFilterOperator] {
        match self {
            Self::Text => &[
                FieldFilterOperator::Eq,
                FieldFilterOperator::Ne,
                FieldFilterOperator::Contains,
                FieldFilterOperator::StartsWith,
                FieldFilterOperator::EndsWith,
                FieldFilterOperator::In,
            ],
            Self::Number
            | Self::Decimal
            | Self::Date
            | Self::DateTime
            => &[
                FieldFilterOperator::Eq,
                FieldFilterOperator::Ne,
                FieldFilterOperator::Gt,
                FieldFilterOperator::Gte,
                FieldFilterOperator::Lt,
                FieldFilterOperator::Lte,
            ],
            Self::CreatedAt | Self::UpdatedAt | Self::Calculation => &[],
            Self::Boolean => &[FieldFilterOperator::Eq, FieldFilterOperator::Ne],
            Self::Select => &[
                FieldFilterOperator::Eq,
                FieldFilterOperator::Ne,
                FieldFilterOperator::In,
                FieldFilterOperator::Contains,
            ],
            Self::Relation => &[
                FieldFilterOperator::Eq,
                FieldFilterOperator::Ne,
                FieldFilterOperator::In,
            ],
            Self::RelationMultiple => &[FieldFilterOperator::Contains, FieldFilterOperator::In],
            Self::Uuid => &[
                FieldFilterOperator::Eq,
                FieldFilterOperator::Ne,
                FieldFilterOperator::In,
                FieldFilterOperator::Contains,
                FieldFilterOperator::StartsWith,
                FieldFilterOperator::EndsWith,
            ],
            Self::Id => &[
                FieldFilterOperator::Eq,
                FieldFilterOperator::Ne,
                FieldFilterOperator::Gt,
                FieldFilterOperator::Gte,
                FieldFilterOperator::Lt,
                FieldFilterOperator::Lte,
                FieldFilterOperator::In,
                FieldFilterOperator::Contains,
                FieldFilterOperator::StartsWith,
                FieldFilterOperator::EndsWith,
            ],
            Self::MultiSelect => &[
                FieldFilterOperator::Eq,
                FieldFilterOperator::Ne,
                FieldFilterOperator::Contains,
                FieldFilterOperator::In,
            ],
            Self::Json => &[FieldFilterOperator::Eq, FieldFilterOperator::Ne, FieldFilterOperator::Contains],
            Self::Role => &[
                FieldFilterOperator::Eq,
                FieldFilterOperator::Ne,
            ],
        }
    }

    pub fn parse_import_value(&self, raw: &str, props: &Value) -> Result<Value, FieldTypeError> {
        definition_for(*self).parse_import_value(raw, props)
    }

    /// Formats a stored value using the field type's CSV export representation.
    pub fn format_export_value(&self, value: &Value, props: &Value) -> Result<String, FieldTypeError> {
        definition_for(*self).format_export_value(value, props)
    }

    pub fn validate_props(&self, props: &Value) -> Result<(), FieldTypeError> {
        definition_for(*self).validate_props(props)
    }

    pub fn validate_value(&self, value: &Value, props: &Value) -> Result<(), FieldTypeError> {
        definition_for(*self).validate_value(value, props)
    }

    pub fn before_create(&self, props: &Value) -> Result<(), FieldTypeError> {
        definition_for(*self).before_create(props)
    }

    pub fn after_create(&self, props: &Value) -> Result<(), FieldTypeError> {
        definition_for(*self).after_create(props)
    }

    pub fn before_update(&self, old_props: &Value, new_props: &Value) -> Result<(), FieldTypeError> {
        definition_for(*self).before_update(old_props, new_props)
    }

    pub fn after_update(&self, old_props: &Value, new_props: &Value) -> Result<(), FieldTypeError> {
        definition_for(*self).after_update(old_props, new_props)
    }

    pub fn before_delete(&self, props: &Value) -> Result<(), FieldTypeError> {
        definition_for(*self).before_delete(props)
    }

    pub fn after_delete(&self, props: &Value) -> Result<(), FieldTypeError> {
        definition_for(*self).after_delete(props)
    }

    pub fn cleanup_field_data_sql(&self, field_uuid: Uuid) -> Option<String> {
        definition_for(*self).cleanup_field_data_sql(field_uuid)
    }

    pub fn before_record_create(
        &self,
        value: Option<&Value>,
        props: &Value,
    ) -> Result<Option<Value>, FieldTypeError> {
        definition_for(*self).before_record_create(value, props)
    }

    pub fn after_record_create(
        &self,
        value: Option<&Value>,
        props: &Value,
    ) -> Result<(), FieldTypeError> {
        definition_for(*self).after_record_create(value, props)
    }

    pub fn before_record_update(
        &self,
        previous: Option<&Value>,
        next: Option<&Value>,
        props: &Value,
    ) -> Result<Option<Value>, FieldTypeError> {
        definition_for(*self).before_record_update(previous, next, props)
    }

    pub fn after_record_update(
        &self,
        previous: Option<&Value>,
        next: Option<&Value>,
        props: &Value,
    ) -> Result<(), FieldTypeError> {
        definition_for(*self).after_record_update(previous, next, props)
    }

    pub fn before_record_delete(
        &self,
        value: Option<&Value>,
        props: &Value,
    ) -> Result<(), FieldTypeError> {
        definition_for(*self).before_record_delete(value, props)
    }

    pub fn after_record_delete(
        &self,
        value: Option<&Value>,
        props: &Value,
    ) -> Result<(), FieldTypeError> {
        definition_for(*self).after_record_delete(value, props)
    }

    pub fn matches_filter(
        &self,
        value: &Value,
        operator: FieldFilterOperator,
        expected: &Value,
    ) -> Result<bool, FieldTypeError> {
        definition_for(*self).matches_filter(value, operator, expected)
    }
}

pub fn validate_field_name(value: &str) -> Result<String, FieldTypeError> {
    let normalized = value.trim();

    if normalized.is_empty() {
        return Err(FieldTypeError::InvalidProps(
            "field name cannot be empty".to_string(),
        ));
    }

    if !normalized
        .chars()
        .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
    {
        return Err(FieldTypeError::InvalidProps(format!(
            "invalid field name '{}': only lowercase letters, numbers and underscores are allowed",
            value
        )));
    }

    if normalized.starts_with(|ch: char| ch.is_ascii_digit()) {
        return Err(FieldTypeError::InvalidProps(format!(
            "invalid field name '{}': it must start with a letter or underscore",
            value
        )));
    }

    Ok(normalized.to_string())
}

impl FromStr for FieldType {
    type Err = FieldTypeError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "text" => Ok(Self::Text),
            "number" => Ok(Self::Number),
            "decimal" => Ok(Self::Decimal),
            "boolean" => Ok(Self::Boolean),
            "date" => Ok(Self::Date),
            "date_time" => Ok(Self::DateTime),
            "created_at" => Ok(Self::CreatedAt),
            "updated_at" => Ok(Self::UpdatedAt),
            "calculation" => Ok(Self::Calculation),
            "select" => Ok(Self::Select),
            "multi_select" => Ok(Self::MultiSelect),
            "json" => Ok(Self::Json),
            "relation" => Ok(Self::Relation),
            "relation_multiple" => Ok(Self::RelationMultiple),
            "uuid" => Ok(Self::Uuid),
            "id" => Ok(Self::Id),
            "role" => Ok(Self::Role),
            _ => Err(FieldTypeError::UnsupportedType(value.to_string())),
        }
    }
}

impl From<FieldType> for String {
    fn from(value: FieldType) -> Self {
        value.as_str().to_string()
    }
}

impl AsRef<str> for FieldType {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

#[allow(dead_code)]
pub trait FieldTypeLifecycle {
    fn before_create(&self, props: &Value) -> Result<(), FieldTypeError>;
    fn after_create(&self, _props: &Value) -> Result<(), FieldTypeError> {
        Ok(())
    }
    fn before_update(&self, _old_props: &Value, new_props: &Value) -> Result<(), FieldTypeError>;
    fn after_update(&self, _old_props: &Value, _new_props: &Value) -> Result<(), FieldTypeError> {
        Ok(())
    }
    fn before_delete(&self, props: &Value) -> Result<(), FieldTypeError>;
    fn after_delete(&self, _props: &Value) -> Result<(), FieldTypeError> {
        Ok(())
    }
    fn validate_props(&self, props: &Value) -> Result<(), FieldTypeError>;
}

impl FieldTypeLifecycle for FieldType {
    fn before_create(&self, props: &Value) -> Result<(), FieldTypeError> {
        self.validate_props(props)
    }

    fn before_update(&self, old_props: &Value, new_props: &Value) -> Result<(), FieldTypeError> {
        let _ = old_props;
        self.validate_props(new_props)
    }

    fn before_delete(&self, props: &Value) -> Result<(), FieldTypeError> {
        self.validate_props(props)
    }

    fn validate_props(&self, props: &Value) -> Result<(), FieldTypeError> {
        self.validate_props(props)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldTypeError {
    UnsupportedType(String),
    InvalidProps(String),
    InvalidOption(String),
    MissingRequiredProp(String),
}

impl std::fmt::Display for FieldTypeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedType(value) => write!(f, "unsupported field type: {value}"),
            Self::InvalidProps(msg) => write!(f, "invalid props: {msg}"),
            Self::InvalidOption(msg) => write!(f, "invalid option: {msg}"),
            Self::MissingRequiredProp(prop) => write!(f, "missing required prop: {prop}"),
        }
    }
}

impl std::error::Error for FieldTypeError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_field_type_is_registered_as_bigint() {
        assert_eq!(FieldType::from_str("id").unwrap(), FieldType::Id);
        assert_eq!(
            FieldType::Id.postgres_sql_type(&Value::Null).unwrap(),
            "BIGINT"
        );
        assert!(FieldType::Id.validate_value(&serde_json::json!(1), &Value::Null).is_ok());
        assert!(FieldType::Id.validate_value(&serde_json::json!(0), &Value::Null).is_err());
    }

    #[test]
    fn new_field_types_are_registered() {
        assert_eq!(FieldType::from_str("created_at").unwrap(), FieldType::CreatedAt);
        assert_eq!(FieldType::from_str("updated_at").unwrap(), FieldType::UpdatedAt);
        assert_eq!(FieldType::from_str("calculation").unwrap(), FieldType::Calculation);
        assert_eq!(
            FieldType::CreatedAt.postgres_sql_type(&Value::Null).unwrap(),
            "TIMESTAMPTZ"
        );
        assert_eq!(
            FieldType::Calculation.postgres_sql_type(&Value::Null).unwrap(),
            "DOUBLE PRECISION"
        );
    }
}
