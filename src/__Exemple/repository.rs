use async_trait::async_trait;
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter,
};

use crate::{entities::{{entity}}s, error::AppError};

#[async_trait]
pub trait {{Entity}}Repository {
    async fn find_all(&self) -> Result<Vec<{{entity}}s::Model>, sea_orm::DbErr>;

    async fn find_by_id(&self, id: i32) -> Result<Option<{{entity}}s::Model>, sea_orm::DbErr>;

    async fn create(
        &self,
        name: String,
    ) -> Result<{{entity}}s::Model, sea_orm::DbErr>;

    async fn update(&self, {{entity}}: {{entity}}s::ActiveModel) -> Result<{{entity}}s::Model, sea_orm::DbErr>;

    async fn delete(&self, id: i32) -> Result<(), sea_orm::DbErr>;
}

#[derive(Clone)]
pub struct SeaOrm{{Entity}}Repository {
    db: DatabaseConnection,
}

impl SeaOrm{{Entity}}Repository {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }
}

#[async_trait]
impl {{Entity}}Repository for SeaOrm{{Entity}}Repository {
    async fn find_all(&self) -> Result<Vec<{{entity}}s::Model>, sea_orm::DbErr> {
        {{entity}}s::Entity::find().all(&self.db).await
    }

    async fn find_by_id(&self, id: i32) -> Result<Option<{{entity}}s::Model>, sea_orm::DbErr> {
        {{entity}}s::Entity::find_by_id(id).one(&self.db).await
    }

    async fn create(
        &self,
        name: String,
    ) -> Result<{{entity}}s::Model, sea_orm::DbErr> {
        
        

        let {{entity}} = {{entity}}s::ActiveModel {
            name: Set(name),
            ..Default::default()
        };

        {{entity}}.insert(&self.db).await
    }

    async fn update(&self, {{entity}}: {{entity}}s::ActiveModel) -> Result<{{entity}}s::Model, sea_orm::DbErr> {
        {{entity}}.update(&self.db).await
    }

    async fn delete(&self, id: i32) -> Result<(), sea_orm::DbErr> {
        {{entity}}s::Entity::delete_by_id(id).exec(&self.db).await?;

        Ok(())
    }
}
