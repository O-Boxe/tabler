use crate::entities::{constant_groups, constants};
use sea_orm::{ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, Set};
use serde_json::Value;
use uuid::Uuid;

#[derive(Clone)]
pub struct ConstantRepository {
    db: DatabaseConnection,
}
impl ConstantRepository {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }
    pub async fn list_groups(&self) -> Result<Vec<constant_groups::Model>, sea_orm::DbErr> {
        constant_groups::Entity::find().all(&self.db).await
    }
    pub async fn list_constants(&self) -> Result<Vec<constants::Model>, sea_orm::DbErr> {
        constants::Entity::find().all(&self.db).await
    }
    pub async fn create_group(
        &self,
        name: String,
        normalized_name: String,
        slug: String,
    ) -> Result<constant_groups::Model, sea_orm::DbErr> {
        constant_groups::ActiveModel {
            uuid: Set(Uuid::new_v4()),
            name: Set(name),
            normalized_name: Set(normalized_name),
            slug: Set(slug),
            ..Default::default()
        }
        .insert(&self.db)
        .await
    }
    pub async fn group_exists(&self, id: Uuid) -> Result<bool, sea_orm::DbErr> {
        Ok(constant_groups::Entity::find_by_id(id)
            .one(&self.db)
            .await?
            .is_some())
    }
    pub async fn delete_group(&self, uuid: Uuid) -> Result<(), sea_orm::DbErr> {
        constant_groups::Entity::delete_by_id(uuid).exec(&self.db).await?;
        Ok(())
    }
    pub async fn create(
        &self,
        name: String,
        normalized_name: String,
        field_type: String,
        props: Value,
        group_uuid: Option<Uuid>,
    ) -> Result<constants::Model, sea_orm::DbErr> {
        constants::ActiveModel {
            uuid: Set(Uuid::new_v4()),
            name: Set(name),
            normalized_name: Set(normalized_name),
            field_type: Set(field_type),
            props: Set(props),
            group_uuid: Set(group_uuid),
            value: Set(None),
            ..Default::default()
        }
        .insert(&self.db)
        .await
    }
    pub async fn get(&self, uuid: Uuid) -> Result<Option<constants::Model>, sea_orm::DbErr> {
        constants::Entity::find_by_id(uuid).one(&self.db).await
    }
    pub async fn find_by_normalized_name(
        &self,
        normalized_name: &str,
    ) -> Result<Vec<constants::Model>, sea_orm::DbErr> {
        constants::Entity::find()
            .filter(constants::Column::NormalizedName.eq(normalized_name))
            .all(&self.db)
            .await
    }
    pub async fn update_props(
        &self,
        model: constants::Model,
        props: Value,
    ) -> Result<constants::Model, sea_orm::DbErr> {
        let mut a: constants::ActiveModel = model.into();
        a.props = Set(props);
        a.updated_at = Set(chrono::Utc::now().into());
        a.update(&self.db).await
    }
    pub async fn delete(&self, uuid: Uuid) -> Result<(), sea_orm::DbErr> {
        constants::Entity::delete_by_id(uuid).exec(&self.db).await?;
        Ok(())
    }
    pub async fn find_grouped(
        &self,
        group_uuid: Uuid,
        name: &str,
    ) -> Result<Option<constants::Model>, sea_orm::DbErr> {
        constants::Entity::find()
            .filter(constants::Column::GroupUuid.eq(group_uuid))
            .filter(constants::Column::NormalizedName.eq(name))
            .one(&self.db)
            .await
    }
    pub async fn find_ungrouped(
        &self,
        name: &str,
    ) -> Result<Option<constants::Model>, sea_orm::DbErr> {
        constants::Entity::find()
            .filter(constants::Column::NormalizedName.eq(name))
            .filter(constants::Column::GroupUuid.is_null())
            .one(&self.db)
            .await
    }
    pub async fn find_group(
        &self,
        normalized_name: &str,
    ) -> Result<Option<constant_groups::Model>, sea_orm::DbErr> {
        constant_groups::Entity::find()
            .filter(constant_groups::Column::NormalizedName.eq(normalized_name))
            .one(&self.db)
            .await
    }
    pub async fn save_value(
        &self,
        model: constants::Model,
        value: Value,
    ) -> Result<(), sea_orm::DbErr> {
        let mut a: constants::ActiveModel = model.into();
        a.value = Set(Some(value));
        a.updated_at = Set(chrono::Utc::now().into());
        a.update(&self.db).await?;
        Ok(())
    }
}
