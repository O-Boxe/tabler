use chrono::Utc;
use sea_orm::{ActiveModelTrait, ColumnTrait, DatabaseTransaction, EntityTrait, QueryFilter, QueryOrder, Set};
use serde_json::Value;
use uuid::Uuid;

use crate::{
    custom_tables::{repository::CustomTableRepository, view_types::validate_view_config},
    entities::custom_table_saved_views,
    error::AppError,
};

#[derive(Clone)]
pub struct CustomTableSavedViewService<R> { repository: R }

impl<R: CustomTableRepository> CustomTableSavedViewService<R> {
    pub fn new(repository: R) -> Self { Self { repository } }

    pub async fn list(&self, table_uuid: Uuid) -> Result<Vec<custom_table_saved_views::Model>, AppError> {
        self.ensure_table(table_uuid).await?;
        custom_table_saved_views::Entity::find()
            .filter(custom_table_saved_views::Column::TableUuid.eq(table_uuid))
            .order_by_asc(custom_table_saved_views::Column::Name)
            .all(self.repository.db()).await.map_err(AppError::from)
    }

    pub async fn get(&self, table_uuid: Uuid, uuid: Uuid) -> Result<custom_table_saved_views::Model, AppError> {
        self.ensure_table(table_uuid).await?;
        custom_table_saved_views::Entity::find_by_id(uuid)
            .filter(custom_table_saved_views::Column::TableUuid.eq(table_uuid))
            .one(self.repository.db()).await.map_err(AppError::from)?
            .ok_or_else(|| AppError::Validation(format!("view {uuid} not found in table {table_uuid}")))
    }

    pub async fn create(&self, table_uuid: Uuid, view_type: String, name: String, config: Value) -> Result<custom_table_saved_views::Model, AppError> {
        self.ensure_table(table_uuid).await?;
        let name = validate_name(name)?;
        self.ensure_name_available(table_uuid, &name, None).await?;
        let fields = self.repository.list_fields_by_table_uuid(table_uuid).await?;
        validate_view_config(&view_type, &config, &fields)?;
        let now = Utc::now().fixed_offset();
        custom_table_saved_views::ActiveModel {
            uuid: Set(Uuid::new_v4()), table_uuid: Set(table_uuid), view_type: Set(view_type),
            name: Set(name), config: Set(config), created_at: Set(now), updated_at: Set(now),
        }.insert(self.repository.db()).await.map_err(AppError::from)
    }

    pub async fn create_in_transaction(&self, transaction: &DatabaseTransaction, table_uuid: Uuid, view_type: String, name: String, config: Value) -> Result<custom_table_saved_views::Model, AppError> {
        let table = self.repository.find_table_by_uuid_in_tx(transaction, table_uuid).await.map_err(AppError::from)?;
        if table.is_none() { return Err(AppError::Validation(format!("table {table_uuid} not found"))); }
        let name = validate_name(name)?;
        let duplicate = custom_table_saved_views::Entity::find()
            .filter(custom_table_saved_views::Column::TableUuid.eq(table_uuid))
            .filter(custom_table_saved_views::Column::Name.eq(&name))
            .one(transaction).await.map_err(AppError::from)?;
        if duplicate.is_some() { return Err(AppError::Validation(format!("a view named '{name}' already exists in this table"))); }
        let fields = self.repository.list_fields_by_table_uuid_in_tx(transaction, table_uuid).await.map_err(AppError::from)?;
        validate_view_config(&view_type, &config, &fields)?;
        let now = Utc::now().fixed_offset();
        custom_table_saved_views::ActiveModel {
            uuid: Set(Uuid::new_v4()), table_uuid: Set(table_uuid), view_type: Set(view_type),
            name: Set(name), config: Set(config), created_at: Set(now), updated_at: Set(now),
        }.insert(transaction).await.map_err(AppError::from)
    }

    pub async fn update(&self, table_uuid: Uuid, uuid: Uuid, view_type: Option<String>, name: Option<String>, config: Option<Value>) -> Result<custom_table_saved_views::Model, AppError> {
        let view = self.get(table_uuid, uuid).await?;
        let next_type = view_type.unwrap_or(view.view_type.clone());
        let next_name = name.map(validate_name).transpose()?.unwrap_or(view.name.clone());
        self.ensure_name_available(table_uuid, &next_name, Some(uuid)).await?;
        let next_config = config.unwrap_or(view.config.clone());
        let fields = self.repository.list_fields_by_table_uuid(table_uuid).await?;
        validate_view_config(&next_type, &next_config, &fields)?;
        let mut active: custom_table_saved_views::ActiveModel = view.into();
        active.view_type = Set(next_type);
        active.name = Set(next_name);
        active.config = Set(next_config);
        active.updated_at = Set(Utc::now().fixed_offset());
        active.update(self.repository.db()).await.map_err(AppError::from)
    }

    pub async fn delete(&self, table_uuid: Uuid, uuid: Uuid) -> Result<(), AppError> {
        self.get(table_uuid, uuid).await?;
        custom_table_saved_views::Entity::delete_by_id(uuid).exec(self.repository.db()).await.map_err(AppError::from)?;
        Ok(())
    }

    async fn ensure_name_available(&self, table_uuid: Uuid, name: &str, except_uuid: Option<Uuid>) -> Result<(), AppError> {
        let mut query = custom_table_saved_views::Entity::find()
            .filter(custom_table_saved_views::Column::TableUuid.eq(table_uuid))
            .filter(custom_table_saved_views::Column::Name.eq(name));
        if let Some(uuid) = except_uuid {
            query = query.filter(custom_table_saved_views::Column::Uuid.ne(uuid));
        }
        if query.one(self.repository.db()).await.map_err(AppError::from)?.is_some() {
            return Err(AppError::Validation(format!("a view named '{name}' already exists in this table")));
        }
        Ok(())
    }

    async fn ensure_table(&self, table_uuid: Uuid) -> Result<(), AppError> {
        self.repository.find_table_by_uuid(table_uuid).await?
            .ok_or_else(|| AppError::Validation(format!("table {table_uuid} not found")))?;
        Ok(())
    }
}

fn validate_name(name: String) -> Result<String, AppError> {
    let name = name.trim();
    if name.is_empty() { return Err(AppError::Validation("view name cannot be empty".into())); }
    Ok(name.to_string())
}
