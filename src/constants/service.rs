use super::repository::ConstantRepository;
use crate::custom_tables::field_type::{FieldLifecycleEvent, FieldType, FieldTypeRegistry};
use crate::error::AppError;
use std::str::FromStr;
use serde_json::Value;
use uuid::Uuid;

const ALLOWED: &[&str] = &[
    "text",
    "number",
    "decimal",
    "select",
    "multi_select",
    "datetime",
    "date",
    "boolean",
    "role",
];
#[derive(Clone)]
pub struct ConstantService {
    repository: ConstantRepository,
}
impl ConstantService {
    pub fn new(repository: ConstantRepository) -> Self {
        Self { repository }
    }
    pub async fn list_groups(&self) -> Result<Vec<crate::entities::constant_groups::Model>, AppError> {
        Ok(self.repository.list_groups().await?)
    }
    pub async fn list_constants(&self) -> Result<Vec<crate::entities::constants::Model>, AppError> {
        Ok(self.repository.list_constants().await?)
    }
    /// Resolves a projection binding (`bind:<uuid>` or `bind:<normalized_name>`)
    /// and returns the constant's current value.
    pub async fn resolve_binding(&self, identifier: &str) -> Result<Value, AppError> {
        let identifier = identifier.trim();
        if identifier.is_empty() {
            return Err(AppError::Validation("constant binding identifier cannot be empty".into()));
        }

        let constant = if let Ok(uuid) = Uuid::parse_str(identifier) {
            self.repository.get(uuid).await?
        } else {
            let matches = self.repository.find_by_normalized_name(identifier).await?;
            match matches.len() {
                0 => None,
                1 => matches.into_iter().next(),
                _ => {
                    return Err(AppError::Validation(format!(
                        "constant binding '{identifier}' is ambiguous; use its UUID instead"
                    )));
                }
            }
        }
        .ok_or_else(|| AppError::Validation(format!("constant not found: {identifier}")))?;

        Ok(constant.value.unwrap_or(Value::Null))
    }

    pub async fn create_group(
        &self,
        name: String,
        normalized_name: String,
        slug: String,
    ) -> Result<crate::entities::constant_groups::Model, AppError> {
        Ok(self
            .repository
            .create_group(name, normalized_name, slug)
            .await?)
    }
    pub async fn delete_group(&self, uuid: Uuid) -> Result<(), AppError> {
        if !self.repository.group_exists(uuid).await? {
            return Err(AppError::Validation("constant group not found".into()));
        }
        self.repository.delete_group(uuid).await?;
        Ok(())
    }
    pub async fn create(
        &self,
        name: String,
        normalized_name: String,
        field_type: String,
        props: Value,
        group_uuid: Option<Uuid>,
    ) -> Result<crate::entities::constants::Model, AppError> {
        let field_type = normalize_type(&field_type)?;
        FieldTypeRegistry::run_hook(&field_type, FieldLifecycleEvent::BeforeCreate, None, &props)
            .map_err(|e| AppError::Validation(e.to_string()))?;
        if let Some(id) = group_uuid {
            if !self.repository.group_exists(id).await? {
                return Err(AppError::Validation("constant group not found".into()));
            }
        }
        let field = self
            .repository
            .create(name, normalized_name, field_type, props, group_uuid)
            .await?;
        FieldTypeRegistry::run_hook(&field.field_type, FieldLifecycleEvent::AfterCreate, None, &field.props)
            .map_err(|e| AppError::Validation(e.to_string()))?;
        Ok(field)
    }
    pub async fn update_props(
        &self,
        uuid: Uuid,
        props: Value,
    ) -> Result<crate::entities::constants::Model, AppError> {
        let model = self
            .repository
            .get(uuid)
            .await?
            .ok_or_else(|| AppError::Validation("constant not found".into()))?;
        FieldTypeRegistry::run_hook(&model.field_type, FieldLifecycleEvent::BeforeUpdate, Some(&model.props), &props)
            .map_err(|e| AppError::Validation(e.to_string()))?;
        if let Some(value) = &model.value {
            let field_type = FieldType::from_str(&model.field_type).map_err(|err| AppError::Validation(err.to_string()))?;
            field_type.before_record_update(Some(value), Some(value), &props)
                .map_err(|e| AppError::Validation(e.to_string()))?;
        }
        let old_props = model.props.clone();
        let field = self.repository.update_props(model, props).await?;
        FieldTypeRegistry::run_hook(&field.field_type, FieldLifecycleEvent::AfterUpdate, Some(&old_props), &field.props)
            .map_err(|e| AppError::Validation(e.to_string()))?;
        Ok(field)
    }
    pub async fn delete(&self, uuid: Uuid) -> Result<(), AppError> {
        let model = self.repository.get(uuid).await?.ok_or_else(|| AppError::Validation("constant not found".into()))?;
        FieldTypeRegistry::run_hook(&model.field_type, FieldLifecycleEvent::BeforeDelete, None, &model.props)
            .map_err(|e| AppError::Validation(e.to_string()))?;
        self.repository.delete(uuid).await?;
        FieldTypeRegistry::run_hook(&model.field_type, FieldLifecycleEvent::AfterDelete, None, &model.props)
            .map_err(|e| AppError::Validation(e.to_string()))?;
        Ok(())
    }
    pub async fn set_values(&self, input: Value) -> Result<(), AppError> {
        let entries = input
            .as_object()
            .ok_or_else(|| AppError::Validation("expected an object".into()))?;
        let mut updates = Vec::new();
        for (key, value) in entries {
            if let Some(nested) = value.as_object() {
                let group = self
                    .repository
                    .find_group(key)
                    .await?
                    .ok_or_else(|| AppError::Validation(format!("group not found: {key}")))?;
                for (field, val) in nested {
                    let model = self
                        .repository
                        .find_grouped(group.uuid, field)
                        .await?
                        .ok_or_else(|| {
                            AppError::Validation(format!("constant not found: {field}"))
                        })?;
                    let field_type = FieldType::from_str(&model.field_type).map_err(|err| AppError::Validation(err.to_string()))?;
                    let next = field_type.before_record_update(model.value.as_ref(), Some(val), &model.props).map_err(|e| AppError::Validation(e.to_string()))?;
                    updates.push((model, next));
                }
            } else {
                let model = if let Ok(id) = Uuid::parse_str(key) {
                    self.repository.get(id).await?
                } else {
                    self.repository.find_ungrouped(key).await?
                }
                .ok_or_else(|| AppError::Validation(format!("constant not found: {key}")))?;
                let field_type = FieldType::from_str(&model.field_type).map_err(|err| AppError::Validation(err.to_string()))?;
                let next = field_type.before_record_update(model.value.as_ref(), Some(value), &model.props).map_err(|e| AppError::Validation(e.to_string()))?;
                updates.push((model, next));
            }
        }
        for (model, value) in updates {
            let field_type = FieldType::from_str(&model.field_type).map_err(|err| AppError::Validation(err.to_string()))?;
            self.repository.save_value(model.clone(), value.clone().unwrap_or(Value::Null)).await?;
            field_type.after_record_update(model.value.as_ref(), value.as_ref(), &model.props).map_err(|e| AppError::Validation(e.to_string()))?;
        }
        Ok(())
    }
}
fn normalize_type(value: &str) -> Result<String, AppError> {
    let normalized = match value.trim().to_ascii_lowercase().as_str() {
        "multiselect" => "multi_select",
        "datetime" => "date_time",
        other => other,
    }
    .to_string();
    if !ALLOWED.contains(&normalized.as_str()) {
        return Err(AppError::Validation(
            "unsupported constant field type".into(),
        ));
    }
    Ok(normalized)
}
