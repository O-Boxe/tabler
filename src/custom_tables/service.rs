use crate::{
    custom_tables::{
        dto::{
            CreateCustomFieldRequest, CreateCustomTableRequest, CustomFieldResponse,
            CustomTableResponse, UpdateCustomTableRequest,
        },
        field_type::{
            FieldLifecycleEvent, FieldType, FieldTypeRegistry,
        },
        repository::CustomTableRepository,
    },
    error::AppError,
};
use std::str::FromStr;

#[derive(Clone)]
pub struct CustomTableService<R> {
    repository: R,
}

impl<R> CustomTableService<R>
where
    R: CustomTableRepository,
{
    pub fn new(repository: R) -> Self {
        Self { repository }
    }

    pub async fn list_tables(&self) -> Result<Vec<CustomTableResponse>, AppError> {
        let tables = self.repository.list_tables().await?;

        Ok(tables.into_iter().map(CustomTableResponse::from).collect())
    }

    pub async fn get_table(&self, uuid: uuid::Uuid) -> Result<CustomTableResponse, AppError> {
        let table = self
            .repository
            .find_table_by_uuid(uuid)
            .await?
            .ok_or(AppError::Validation(format!("table {} not found", uuid)))?;

        Ok(table.into())
    }

    pub async fn create_table(
        &self,
        payload: CreateCustomTableRequest,
    ) -> Result<CustomTableResponse, AppError> {
        let plural_name = payload.plural_name.trim();
        let singular_name = payload.singular_name.trim();

        if plural_name.is_empty() || singular_name.is_empty() {
            return Err(AppError::Validation(
                "plural_name and singular_name are required".to_string(),
            ));
        }

        let normalized_name = normalize_name(plural_name);
        let slug = slugify(&normalized_name);

        let table = self
            .repository
            .create_table(
                plural_name.to_string(),
                singular_name.to_string(),
                payload.symbol.trim().to_string(),
                normalized_name,
                slug,
            )
            .await?;

        Ok(table.into())
    }

    pub async fn update_table(
        &self,
        uuid: uuid::Uuid,
        payload: UpdateCustomTableRequest,
    ) -> Result<CustomTableResponse, AppError> {
        let model = self
            .repository
            .find_table_by_uuid(uuid)
            .await?
            .ok_or(AppError::Validation(format!("table {} not found", uuid)))?;

        let plural_name = payload.plural_name.map(|v| v.trim().to_string());
        let singular_name = payload.singular_name.map(|v| v.trim().to_string());
        let symbol = payload.symbol.map(|v| v.trim().to_string());

        let normalized_name = plural_name
            .clone()
            .map(|value| normalize_name(&value))
            .or(Some(model.normalized_name.clone()));
        let slug = normalized_name
            .clone()
            .map(|value| slugify(&value));

        let table = self
            .repository
            .update_table(
                model,
                plural_name,
                singular_name,
                symbol,
                normalized_name,
                slug,
            )
            .await?;

        Ok(table.into())
    }

    pub async fn delete_table(&self, uuid: uuid::Uuid) -> Result<(), AppError> {
        self.repository.find_table_by_uuid(uuid).await?.ok_or_else(|| {
            AppError::Validation(format!("table {} not found", uuid))
        })?;

        self.repository.delete_table(uuid).await?;

        Ok(())
    }

    pub async fn list_fields_by_table_uuid(
        &self,
        table_uuid: uuid::Uuid,
    ) -> Result<Vec<CustomFieldResponse>, AppError> {
        let fields = self.repository.list_fields_by_table_uuid(table_uuid).await?;

        Ok(fields.into_iter().map(CustomFieldResponse::from).collect())
    }

    pub async fn create_field(
        &self,
        table_uuid: uuid::Uuid,
        payload: CreateCustomFieldRequest,
    ) -> Result<CustomFieldResponse, AppError> {
        self.repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or(AppError::Validation(format!("table {} not found", table_uuid)))?;

        let name = payload.name.trim();
        if name.is_empty() {
            return Err(AppError::Validation("field name is required".to_string()));
        }

        let field_type_name = payload.field_type.as_str();
        let props = payload.props.clone().unwrap_or(serde_json::json!({}));
        FieldTypeRegistry::run_hook(
            field_type_name,
            FieldLifecycleEvent::BeforeCreate,
            None,
            &props,
        )
        .map_err(|err| AppError::Validation(err.to_string()))?;

        let normalized_name = normalize_name(name);
        let field = self
            .repository
            .create_field(
                table_uuid,
                name.to_string(),
                normalized_name,
                field_type_name.to_string(),
                payload.is_unique.unwrap_or(false),
                payload.is_required.unwrap_or(false),
                props,
            )
            .await?;

        let field_response = CustomFieldResponse::from(field.clone());
        let field_type = FieldType::from_str(field_type_name)
            .map_err(|err| AppError::Validation(err.to_string()))?;
        field_type
            .after_create(&field_response.props)
            .map_err(|err| AppError::Validation(err.to_string()))?;

        Ok(field_response)
    }

    pub async fn update_field(
        &self,
        field_uuid: uuid::Uuid,
        name: Option<String>,
        field_type: Option<FieldType>,
        is_unique: Option<bool>,
        is_required: Option<bool>,
        props: Option<serde_json::Value>,
    ) -> Result<CustomFieldResponse, AppError> {
        let field = self
            .repository
            .find_field_by_uuid(field_uuid)
            .await?
            .ok_or(AppError::Validation(format!("field {} not found", field_uuid)))?;

        let old_props = field.props.clone();
        let next_props = props.clone().unwrap_or_else(|| field.props.clone());

        if let Some(field_type) = &field_type {
            FieldTypeRegistry::run_hook(
                field_type.as_str(),
                FieldLifecycleEvent::BeforeUpdate,
                Some(&old_props),
                &next_props,
            )
            .map_err(|err| AppError::Validation(err.to_string()))?;
        }

        let next_name = name.map(|n| n.trim().to_string());
        let next_normalized = next_name
            .clone()
            .map(|n| normalize_name(&n))
            .or(Some(field.normalized_name.clone()));

        let updated = self
            .repository
            .update_field(
                field,
                next_name,
                next_normalized,
                field_type.map(|t| t.as_str().to_string()),
                is_unique,
                is_required,
                props,
            )
            .await?;

        let response = CustomFieldResponse::from(updated.clone());
        if let Some(field_type) = &field_type {
            field_type
                .after_update(&old_props, &response.props)
                .map_err(|err| AppError::Validation(err.to_string()))?;
        }

        Ok(response)
    }

    pub async fn delete_field(&self, field_uuid: uuid::Uuid) -> Result<(), AppError> {
        let field = self
            .repository
            .find_field_by_uuid(field_uuid)
            .await?
            .ok_or(AppError::Validation(format!("field {} not found", field_uuid)))?;

        let props = field.props.clone();
        let field_type = FieldType::from_str(field.r#type.as_str())
            .map_err(|err| AppError::Validation(err.to_string()))?;

        field_type
            .before_delete(&props)
            .map_err(|err| AppError::Validation(err.to_string()))?;

        self.repository.delete_field(field_uuid).await?;

        field_type
            .after_delete(&props)
            .map_err(|err| AppError::Validation(err.to_string()))?;

        Ok(())
    }
}

fn normalize_name(value: &str) -> String {
    let value = value
        .trim()
        .to_lowercase()
        .chars()
        .map(|ch| match ch {
            ' ' | '-' => '_',
            c if c.is_ascii_alphanumeric() => c,
            _ => '_',
        })
        .collect::<String>();

    value
        .split('_')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}

fn slugify(value: &str) -> String {
    let base = normalize_name(value);
    if base.is_empty() {
        return "table".to_string();
    }
    base
}
