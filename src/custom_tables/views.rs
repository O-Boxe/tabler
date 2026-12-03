use chrono::Utc;
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, QueryOrder, Set};
use serde_json::Value;
use std::str::FromStr;
use uuid::Uuid;

use crate::{
    custom_tables::{
        dto::{
            CreateCustomTableViewRequest, CustomTableViewResponse, UpdateCustomTableViewRequest,
        },
        field_type::FieldType,
        repository::CustomTableRepository,
    },
    entities::{custom_table_fields, custom_table_views},
    error::AppError,
};

#[derive(Clone)]
pub struct CustomTableViewService<R> {
    repository: R,
}

impl<R> CustomTableViewService<R>
where
    R: CustomTableRepository,
{
    pub fn new(repository: R) -> Self {
        Self { repository }
    }

    pub async fn list_views(
        &self,
        table_uuid: Uuid,
    ) -> Result<Vec<CustomTableViewResponse>, AppError> {
        self.ensure_table_exists(table_uuid).await?;
        let fields = self
            .repository
            .list_fields_by_table_uuid(table_uuid)
            .await?;
        let views = custom_table_views::Entity::find()
            .filter(custom_table_views::Column::TableUuid.eq(table_uuid))
            .order_by_asc(custom_table_views::Column::Name)
            .all(self.repository.db())
            .await
            .map_err(AppError::from)?;

        views
            .into_iter()
            .map(|view| {
                validate_layout(&view.layout, &fields)?;
                Ok(view.into())
            })
            .collect()
    }

    pub async fn get_view(
        &self,
        table_uuid: Uuid,
        view_uuid: Uuid,
    ) -> Result<CustomTableViewResponse, AppError> {
        self.ensure_table_exists(table_uuid).await?;
        let view = self.find_view(table_uuid, view_uuid).await?;
        let fields = self
            .repository
            .list_fields_by_table_uuid(table_uuid)
            .await?;
        validate_layout(&view.layout, &fields)?;
        Ok(view.into())
    }

    pub async fn create_view(
        &self,
        table_uuid: Uuid,
        request: CreateCustomTableViewRequest,
    ) -> Result<CustomTableViewResponse, AppError> {
        self.ensure_table_exists(table_uuid).await?;
        let name = validate_view_name(request.name)?;
        self.ensure_view_name_available(table_uuid, &name, None)
            .await?;
        let fields = self
            .repository
            .list_fields_by_table_uuid(table_uuid)
            .await?;
        validate_layout(&request.layout, &fields)?;

        let now = Utc::now().fixed_offset();
        let view = custom_table_views::ActiveModel {
            uuid: Set(Uuid::new_v4()),
            table_uuid: Set(table_uuid),
            name: Set(name),
            layout: Set(request.layout),
            created_at: Set(now),
            updated_at: Set(now),
        }
        .insert(self.repository.db())
        .await
        .map_err(AppError::from)?;

        Ok(view.into())
    }

    pub async fn update_view(
        &self,
        table_uuid: Uuid,
        view_uuid: Uuid,
        request: UpdateCustomTableViewRequest,
    ) -> Result<CustomTableViewResponse, AppError> {
        self.ensure_table_exists(table_uuid).await?;
        let view = self.find_view(table_uuid, view_uuid).await?;
        let fields = self
            .repository
            .list_fields_by_table_uuid(table_uuid)
            .await?;
        let name = request
            .name
            .map(validate_view_name)
            .transpose()?
            .unwrap_or_else(|| view.name.clone());
        self.ensure_view_name_available(table_uuid, &name, Some(view_uuid))
            .await?;
        let layout = request.layout.unwrap_or_else(|| view.layout.clone());
        validate_layout(&layout, &fields)?;

        let mut active: custom_table_views::ActiveModel = view.into();
        active.name = Set(name);
        active.layout = Set(layout);
        active.updated_at = Set(Utc::now().fixed_offset());

        active
            .update(self.repository.db())
            .await
            .map(Into::into)
            .map_err(AppError::from)
    }

    pub async fn delete_view(&self, table_uuid: Uuid, view_uuid: Uuid) -> Result<(), AppError> {
        self.ensure_table_exists(table_uuid).await?;
        self.find_view(table_uuid, view_uuid).await?;
        custom_table_views::Entity::delete_by_id(view_uuid)
            .exec(self.repository.db())
            .await
            .map_err(AppError::from)?;
        Ok(())
    }

    async fn ensure_table_exists(&self, table_uuid: Uuid) -> Result<(), AppError> {
        self.repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or_else(|| AppError::Validation(format!("table {} not found", table_uuid)))?;
        Ok(())
    }

    async fn find_view(
        &self,
        table_uuid: Uuid,
        view_uuid: Uuid,
    ) -> Result<custom_table_views::Model, AppError> {
        custom_table_views::Entity::find_by_id(view_uuid)
            .filter(custom_table_views::Column::TableUuid.eq(table_uuid))
            .one(self.repository.db())
            .await
            .map_err(AppError::from)?
            .ok_or_else(|| {
                AppError::Validation(format!(
                    "view {} not found in table {}",
                    view_uuid, table_uuid
                ))
            })
    }

    async fn ensure_view_name_available(
        &self,
        table_uuid: Uuid,
        name: &str,
        except_view_uuid: Option<Uuid>,
    ) -> Result<(), AppError> {
        let mut query = custom_table_views::Entity::find()
            .filter(custom_table_views::Column::TableUuid.eq(table_uuid))
            .filter(custom_table_views::Column::Name.eq(name));
        if let Some(view_uuid) = except_view_uuid {
            query = query.filter(custom_table_views::Column::Uuid.ne(view_uuid));
        }
        if query
            .one(self.repository.db())
            .await
            .map_err(AppError::from)?
            .is_some()
        {
            return Err(AppError::Validation(format!(
                "a view named '{}' already exists in this table",
                name
            )));
        }
        Ok(())
    }
}

pub fn validate_layout(
    layout: &Value,
    fields: &[custom_table_fields::Model],
) -> Result<(), AppError> {
    let components = layout.as_array().ok_or_else(|| {
        AppError::Validation("view layout must be an array of components".to_string())
    })?;

    for component in components {
        validate_component(component, fields)?;
    }
    Ok(())
}

fn validate_component(
    component: &Value,
    fields: &[custom_table_fields::Model],
) -> Result<(), AppError> {
    let object = component.as_object().ok_or_else(|| {
        AppError::Validation("each view component must be a JSON object".to_string())
    })?;
    let component_type = object.get("type").and_then(Value::as_str).ok_or_else(|| {
        AppError::Validation("each view component requires a string type".to_string())
    })?;

    match component_type {
        "block_2" | "block_3" => {
            ensure_component_keys(object, &["type", "children"])?;
            let children = object
                .get("children")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    AppError::Validation(format!(
                        "{component_type} component children must be an array"
                    ))
                })?;
            let expected_count = if component_type == "block_2" { 2 } else { 3 };
            if children.len() != expected_count {
                return Err(AppError::Validation(format!(
                    "{component_type} component must have exactly {expected_count} children"
                )));
            }
            for child in children {
                validate_component(child, fields)?;
            }
            Ok(())
        }
        "field_value" => {
            ensure_component_keys(object, &["type", "field_uuid"])?;
            find_component_field(object, fields)?;
            Ok(())
        }
        "select_steps" => {
            ensure_component_keys(object, &["type", "field_uuid", "order"])?;
            let field = find_component_field(object, fields)?;
            if FieldType::from_str(&field.r#type)
                .map_err(|error| AppError::Validation(error.to_string()))?
                != FieldType::Select
            {
                return Err(AppError::Validation(format!(
                    "select_steps component requires a select field, but '{}' has type '{}'",
                    field.name, field.r#type
                )));
            }
            let order = object
                .get("order")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    AppError::Validation(
                        "select_steps component order must be an array".to_string(),
                    )
                })?;
            let options = field
                .props
                .get("options")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    AppError::Validation(format!(
                        "select field '{}' must define an options array",
                        field.name
                    ))
                })?;
            let option_values = options
                .iter()
                .map(|option| option.get("value").unwrap_or(option))
                .collect::<Vec<_>>();
            let mut seen = Vec::with_capacity(order.len());
            for value in order {
                if !option_values.contains(&value) {
                    return Err(AppError::Validation(format!(
                        "select_steps order contains a value not present in field '{}'",
                        field.name
                    )));
                }
                if seen.contains(&value) {
                    return Err(AppError::Validation(
                        "select_steps order cannot contain duplicate values".to_string(),
                    ));
                }
                seen.push(value);
            }
            Ok(())
        }
        _ => Err(AppError::Validation(format!(
            "unsupported view component type '{component_type}'"
        ))),
    }
}

fn ensure_component_keys(
    object: &serde_json::Map<String, Value>,
    allowed_keys: &[&str],
) -> Result<(), AppError> {
    if let Some(key) = object
        .keys()
        .find(|key| !allowed_keys.contains(&key.as_str()))
    {
        return Err(AppError::Validation(format!(
            "unexpected property '{key}' in view component"
        )));
    }
    Ok(())
}

fn find_component_field<'a>(
    component: &serde_json::Map<String, Value>,
    fields: &'a [custom_table_fields::Model],
) -> Result<&'a custom_table_fields::Model, AppError> {
    let field_uuid = component
        .get("field_uuid")
        .and_then(Value::as_str)
        .and_then(|value| Uuid::parse_str(value).ok())
        .ok_or_else(|| {
            AppError::Validation("view component requires a valid field_uuid".to_string())
        })?;

    fields
        .iter()
        .find(|field| field.uuid == field_uuid)
        .ok_or_else(|| {
            AppError::Validation(format!(
                "field {} does not belong to the custom table",
                field_uuid
            ))
        })
}

pub fn layout_references_field(layout: &Value, field_uuid: Uuid) -> bool {
    match layout {
        Value::Array(items) => items
            .iter()
            .any(|item| layout_references_field(item, field_uuid)),
        Value::Object(object) => {
            object
                .get("field_uuid")
                .and_then(Value::as_str)
                .and_then(|value| Uuid::parse_str(value).ok())
                == Some(field_uuid)
                || object
                    .get("children")
                    .is_some_and(|children| layout_references_field(children, field_uuid))
        }
        _ => false,
    }
}

fn validate_view_name(name: String) -> Result<String, AppError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::Validation(
            "view name cannot be empty".to_string(),
        ));
    }
    Ok(name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::custom_tables::{
        dto::{CreateCustomFieldRequest, CreateCustomTableRequest},
        repository::SeaOrmCustomTableRepository,
        service::CustomTableService,
    };
    use chrono::Utc;
    use sea_orm::Database;
    use serde_json::json;

    fn field(field_type: &str, props: Value) -> custom_table_fields::Model {
        custom_table_fields::Model {
            uuid: Uuid::parse_str("9a4ff4fd-a15f-46a1-9e7b-56590a44d84d").unwrap(),
            table_uuid: Uuid::parse_str("fa8f091e-90e3-48ee-9d8e-6ccfbace7e4f").unwrap(),
            name: "Status".to_string(),
            normalized_name: "status".to_string(),
            r#type: field_type.to_string(),
            is_unique: false,
            is_required: false,
            props,
            created_at: Utc::now().fixed_offset(),
            updated_at: Utc::now().fixed_offset(),
        }
    }

    #[test]
    fn validates_nested_two_and_three_child_blocks() {
        let fields = vec![field("text", json!({}))];
        let layout = json!([
            {
                "type": "block_3",
                "children": [
                    { "type": "field_value", "field_uuid": fields[0].uuid },
                    { "type": "block_2", "children": [
                        { "type": "field_value", "field_uuid": fields[0].uuid },
                        { "type": "field_value", "field_uuid": fields[0].uuid }
                    ]},
                    { "type": "field_value", "field_uuid": fields[0].uuid }
                ]
            }
        ]);
        assert!(validate_layout(&layout, &fields).is_ok());
    }

    #[test]
    fn rejects_blocks_with_the_wrong_number_of_children() {
        let fields = vec![];
        let layout = json!([{
            "type": "block_3",
            "children": [
                { "type": "field_value", "field_uuid": Uuid::new_v4() },
                { "type": "field_value", "field_uuid": Uuid::new_v4() }
            ]
        }]);
        assert!(validate_layout(&layout, &fields).is_err());
    }

    #[test]
    fn select_steps_requires_select_field_and_valid_unique_option_order() {
        let fields = vec![field(
            "select",
            json!({ "options": [
                { "value": "todo", "label": "À faire" },
                { "value": "done", "label": "Terminé" }
            ] }),
        )];
        let valid = json!([{
            "type": "select_steps",
            "field_uuid": fields[0].uuid,
            "order": ["done", "todo"]
        }]);
        assert!(validate_layout(&valid, &fields).is_ok());

        let duplicate = json!([{
            "type": "select_steps",
            "field_uuid": fields[0].uuid,
            "order": ["done", "done"]
        }]);
        assert!(validate_layout(&duplicate, &fields).is_err());

        let wrong_type = vec![field("text", json!({}))];
        let incompatible = json!([{
            "type": "select_steps",
            "field_uuid": wrong_type[0].uuid,
            "order": []
        }]);
        assert!(validate_layout(&incompatible, &wrong_type).is_err());
    }

    #[test]
    fn select_steps_rejects_values_not_defined_by_the_field() {
        let fields = vec![field("select", json!({ "options": ["todo", "done"] }))];
        let invalid = json!([{
            "type": "select_steps",
            "field_uuid": fields[0].uuid,
            "order": ["todo", "blocked"]
        }]);
        assert!(validate_layout(&invalid, &fields).is_err());
    }

    #[test]
    fn detects_field_references_inside_nested_blocks() {
        let field_uuid = Uuid::new_v4();
        let layout = json!([{
            "type": "block_2",
            "children": [
                { "type": "field_value", "field_uuid": Uuid::new_v4() },
                {
                    "type": "block_2",
                    "children": [
                        { "type": "field_value", "field_uuid": field_uuid },
                        { "type": "field_value", "field_uuid": Uuid::new_v4() }
                    ]
                }
            ]
        }]);
        assert!(layout_references_field(&layout, field_uuid));
    }

    async fn test_db() -> sea_orm::DatabaseConnection {
        dotenvy::dotenv().ok();
        let database_url = std::env::var("DATABASE_URL").unwrap_or_else(|_| {
            "postgres://postgres:postgres@localhost:5432/seaorm_api".to_string()
        });
        Database::connect(&database_url)
            .await
            .expect("failed to connect to test PostgreSQL database")
    }

    #[tokio::test]
    async fn manages_multiple_views_and_protects_referenced_fields() {
        let db = test_db().await;
        let repository = SeaOrmCustomTableRepository::new(db);
        let table_service = CustomTableService::new(repository.clone());
        let view_service = CustomTableViewService::new(repository);
        let table = table_service
            .create_table(CreateCustomTableRequest {
                plural_name: format!("views_{}", Uuid::new_v4()),
                singular_name: "view record".to_string(),
                symbol: "V".to_string(),
            })
            .await
            .expect("custom table should be created");
        let status_field = table_service
            .create_field(
                table.uuid,
                CreateCustomFieldRequest {
                    name: "status".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Select,
                    is_unique: Some(false),
                    is_required: Some(false),
                    props: Some(json!({
                        "options": [
                            { "value": "todo", "label": "To do" },
                            { "value": "done", "label": "Done" }
                        ]
                    })),
                },
            )
            .await
            .expect("select field should be created");
        let layout = json!([{
            "type": "block_2",
            "children": [
                { "type": "field_value", "field_uuid": status_field.uuid },
                {
                    "type": "select_steps",
                    "field_uuid": status_field.uuid,
                    "order": ["todo", "done"]
                }
            ]
        }]);

        let first_view = view_service
            .create_view(
                table.uuid,
                CreateCustomTableViewRequest {
                    name: "Main".to_string(),
                    layout: layout.clone(),
                },
            )
            .await
            .expect("first view should be created");
        let second_view = view_service
            .create_view(
                table.uuid,
                CreateCustomTableViewRequest {
                    name: "Compact".to_string(),
                    layout: json!([]),
                },
            )
            .await
            .expect("second view should be created");

        assert_eq!(
            view_service
                .list_views(table.uuid)
                .await
                .expect("views should be listed")
                .len(),
            2
        );
        assert_eq!(
            view_service
                .get_view(table.uuid, first_view.uuid)
                .await
                .expect("view should be fetched")
                .layout,
            layout
        );
        assert!(table_service.delete_field(status_field.uuid).await.is_err());

        view_service
            .delete_view(table.uuid, first_view.uuid)
            .await
            .expect("view should be deleted");
        table_service
            .delete_field(status_field.uuid)
            .await
            .expect("unused field should be deletable");
        view_service
            .delete_view(table.uuid, second_view.uuid)
            .await
            .expect("second view should be deleted");
        table_service
            .delete_table(table.uuid)
            .await
            .expect("test table should be deleted");
    }
}
