use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
};

use serde_json::Value;
use ::uuid::Uuid;

use super::field_type::{FieldFilterOperator, FieldType, FieldTypeError};

pub mod boolean;
pub mod calculation;
pub mod custom_email;
pub mod date;
pub mod datetime;
pub mod id;
pub mod decimal;
pub mod json;
pub mod multiselect;
pub mod number;
pub mod relation;
pub mod relation_multiple;
pub mod select;
pub mod text;
pub mod timestamps;
pub mod uuid;
pub mod role;
pub mod file;

#[derive(Debug, Clone, serde::Serialize)]
pub struct FieldTransformationDefinition {
    pub name: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub arguments: Vec<TransformationArgumentDefinition>,
}
#[derive(Debug, Clone, serde::Serialize)]
pub struct TransformationArgumentDefinition {
    pub name: &'static str,
    pub label: &'static str,
    pub required: bool,
    #[serde(default)]
    pub options: Vec<TransformationArgumentOption>,
}
#[derive(Debug, Clone, serde::Serialize)]
pub struct TransformationArgumentOption {
    pub label: &'static str,
    pub value: &'static str,
}

pub trait FieldTypeDefinition: Send + Sync {
    fn supported_transformations(&self) -> Vec<FieldTransformationDefinition> { Vec::new() }
    fn apply_transformation(&self, _value: Value, expression: &str) -> Result<Value, FieldTypeError> {
        Err(FieldTypeError::InvalidProps(format!("transformation '{}' is not supported for field type '{}'", expression, self.name())))
    }

    fn name(&self) -> &'static str;

    /// Converts a raw value from an imported file into this field type's JSON representation.
    /// Implementations must define their own import format; there is intentionally no default.
    fn parse_import_value(&self, raw: &str, props: &Value) -> Result<Value, FieldTypeError>;

    /// Converts a stored value to the textual representation accepted by CSV import.
    /// Types with a delimited import representation should override this method.
    fn format_export_value(&self, value: &Value, _props: &Value) -> Result<String, FieldTypeError> {
        match value {
            Value::Null => Ok(String::new()),
            Value::String(value) => Ok(value.clone()),
            value => serde_json::to_string(value).map_err(|error| {
                FieldTypeError::InvalidProps(format!("could not serialize value for CSV export: {error}"))
            }),
        }
    }

    fn validate_props(&self, props: &Value) -> Result<(), FieldTypeError>;

    fn postgres_sql_type(&self, _props: &Value) -> Result<String, FieldTypeError> {
        Ok("TEXT".to_string())
    }

    fn postgres_sql_default(&self, _props: &Value) -> Result<Option<String>, FieldTypeError> {
        Ok(None)
    }

    fn validate_value(&self, value: &Value, props: &Value) -> Result<(), FieldTypeError> {
        self.validate_props(props)?;
        let _ = value;
        Ok(())
    }

    fn before_create(&self, props: &Value) -> Result<(), FieldTypeError> {
        self.validate_props(props)
    }

    fn after_create(&self, _props: &Value) -> Result<(), FieldTypeError> {
        Ok(())
    }

    fn before_update(&self, _old_props: &Value, new_props: &Value) -> Result<(), FieldTypeError> {
        self.validate_props(new_props)
    }

    fn after_update(
        &self,
        _old_props: &Value,
        _new_props: &Value,
    ) -> Result<(), FieldTypeError> {
        Ok(())
    }

    fn before_delete(&self, props: &Value) -> Result<(), FieldTypeError> {
        self.validate_props(props)
    }

    fn after_delete(&self, _props: &Value) -> Result<(), FieldTypeError> {
        Ok(())
    }

    fn cleanup_field_data_sql(&self, _field_uuid: Uuid) -> Option<String> {
        None
    }

    fn before_record_create(
        &self,
        value: Option<&Value>,
        _props: &Value,
    ) -> Result<Option<Value>, FieldTypeError> {
        Ok(value.cloned())
    }

    fn after_record_create(
        &self,
        _value: Option<&Value>,
        _props: &Value,
    ) -> Result<(), FieldTypeError> {
        Ok(())
    }

    fn before_record_update(
        &self,
        _previous: Option<&Value>,
        next: Option<&Value>,
        _props: &Value,
    ) -> Result<Option<Value>, FieldTypeError> {
        Ok(next.cloned())
    }

    fn after_record_update(
        &self,
        _previous: Option<&Value>,
        _next: Option<&Value>,
        _props: &Value,
    ) -> Result<(), FieldTypeError> {
        Ok(())
    }

    fn before_record_delete(
        &self,
        _value: Option<&Value>,
        _props: &Value,
    ) -> Result<(), FieldTypeError> {
        Ok(())
    }

    fn after_record_delete(
        &self,
        _value: Option<&Value>,
        _props: &Value,
    ) -> Result<(), FieldTypeError> {
        Ok(())
    }

    fn filter_value(&self, value: &Value, props: &Value) -> Result<(), FieldTypeError> {
        self.validate_props(props)?;
        let _ = value;
        Ok(())
    }

    fn build_sql_filter(
        &self,
        field_name: &str,
        operator: FieldFilterOperator,
        expected: &Value,
    ) -> Result<String, FieldTypeError> {
        let _ = field_name;
        let _ = operator;
        let _ = expected;
        Err(FieldTypeError::InvalidProps(format!(
            "operator {} is not supported for this field type",
            operator.as_str()
        )))
    }

    fn matches_filter(&self, value: &Value, operator: FieldFilterOperator, expected: &Value) -> Result<bool, FieldTypeError> {
        let _ = value;
        let _ = operator;
        let _ = expected;
        Err(FieldTypeError::InvalidProps(format!(
            "operator {} is not supported for this field type",
            operator.as_str()
        )))
    }
}

pub type FieldDefinition = Arc<dyn FieldTypeDefinition + Send + Sync>;

static FIELD_TYPE_REGISTRY: OnceLock<Mutex<HashMap<String, FieldDefinition>>> = OnceLock::new();

fn registry() -> &'static Mutex<HashMap<String, FieldDefinition>> {
    FIELD_TYPE_REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn all_field_types() -> &'static [FieldType] {
    &[
        FieldType::Text,
        FieldType::Number,
        FieldType::Decimal,
        FieldType::Boolean,
        FieldType::Date,
        FieldType::DateTime,
        FieldType::CreatedAt,
        FieldType::UpdatedAt,
        FieldType::Calculation,
        FieldType::Select,
        FieldType::MultiSelect,
        FieldType::Json,
        FieldType::Relation,
        FieldType::RelationMultiple,
        FieldType::Uuid,
        FieldType::Id,
        FieldType::Role,
        FieldType::File,
    ]
}

pub fn register_field_type<T>(definition: T)
where
    T: FieldTypeDefinition + 'static,
{
    let name = definition.name().to_string();
    register_field_type_named(&name, definition);
}

pub fn register_field_type_named<T>(name: &str, definition: T)
where
    T: FieldTypeDefinition + 'static,
{
    let mut registry = registry().lock().unwrap();
    registry.insert(name.trim().to_ascii_lowercase(), Arc::new(definition));
}

pub fn ensure_default_registry() {
    let mut registry = registry().lock().unwrap();
    if registry.is_empty() {
        registry.insert("text".to_string(), Arc::new(text::TextFieldType));
        registry.insert("number".to_string(), Arc::new(number::NumberFieldType));
        registry.insert("decimal".to_string(), Arc::new(decimal::DecimalFieldType));
        registry.insert("boolean".to_string(), Arc::new(boolean::BooleanFieldType));
        registry.insert("date".to_string(), Arc::new(date::DateFieldType));
        registry.insert("date_time".to_string(), Arc::new(datetime::DateTimeFieldType));
        registry.insert("created_at".to_string(), Arc::new(timestamps::CreatedAtFieldType));
        registry.insert("updated_at".to_string(), Arc::new(timestamps::UpdatedAtFieldType));
        registry.insert("calculation".to_string(), Arc::new(calculation::CalculationFieldType));
        registry.insert("select".to_string(), Arc::new(select::SelectFieldType));
        registry.insert("multi_select".to_string(), Arc::new(multiselect::MultiSelectFieldType));
        registry.insert("json".to_string(), Arc::new(json::JsonFieldType));
        registry.insert("relation".to_string(), Arc::new(relation::RelationFieldType));
        registry.insert(
            "relation_multiple".to_string(),
            Arc::new(relation_multiple::RelationMultipleFieldType),
        );
        registry.insert("uuid".to_string(), Arc::new(uuid::UuidFieldType));
        registry.insert("id".to_string(), Arc::new(id::IdFieldType));
        registry.insert("role".to_string(), Arc::new(role::RoleFieldType));
        registry.insert("file".to_string(), Arc::new(file::FileFieldType));
    }
}

pub fn get_field_definition(name: &str) -> Option<FieldDefinition> {
    ensure_default_registry();
    let normalized = name.trim().to_ascii_lowercase();
    registry().lock().unwrap().get(&normalized).cloned()
}

pub fn resolve_field_definition(name: &str) -> Result<FieldDefinition, FieldTypeError> {
    get_field_definition(name).ok_or_else(|| FieldTypeError::UnsupportedType(name.to_string()))
}

pub fn definition_for(field_type: FieldType) -> FieldDefinition {
    let name = field_type.as_str();
    get_field_definition(name).expect("standard field type should always be registered")
}

#[allow(dead_code)]
pub fn register_demo_custom_type() {
    register_field_type_named("email", custom_email::EmailFieldType);
}

#[allow(dead_code)]
pub fn validate_demo_custom_email(value: &str) -> Result<(), FieldTypeError> {
    register_demo_custom_type();
    let definition = resolve_field_definition("email")?;
    definition.validate_value(&Value::String(value.to_string()), &Value::Null)
}

/// Parses pipe-separated transformation arguments while respecting quoted values.
pub fn parse_transformation_args(input: &str) -> Result<Vec<String>, FieldTypeError> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;

    for ch in input.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }

        if ch == '\\' {
            escaped = true;
            continue;
        }

        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else {
                current.push(ch);
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
        } else if ch == '|' {
            args.push(current.trim().to_string());
            current.clear();
        } else {
            current.push(ch);
        }
    }

    if quote.is_some() {
        return Err(FieldTypeError::InvalidProps(
            "unclosed quote in transformation arguments".into(),
        ));
    }

    if escaped {
        current.push('\\');
    }

    if !input.is_empty() {
        args.push(current.trim().to_string());
    }

    Ok(args)
}
