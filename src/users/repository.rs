use async_trait::async_trait;
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter,
};

use crate::{entities::users, error::AppError};

#[async_trait]
pub trait UserRepository {
    async fn find_all(&self) -> Result<Vec<users::Model>, sea_orm::DbErr>;

    async fn find_by_id(&self, id: i32) -> Result<Option<users::Model>, sea_orm::DbErr>;

    async fn find_by_email(&self, email: &str) -> Result<Option<users::Model>, sea_orm::DbErr>;

    async fn create(
        &self,
        firstname: String,
        lastname: String,
        email: String,
        password_hash: String,
    ) -> Result<users::Model, sea_orm::DbErr>;

    async fn update(&self, user: users::ActiveModel) -> Result<users::Model, sea_orm::DbErr>;

    async fn delete(&self, id: i32) -> Result<(), sea_orm::DbErr>;
}

#[derive(Clone)]
pub struct SeaOrmUserRepository {
    db: DatabaseConnection,
}

impl SeaOrmUserRepository {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }
}

#[async_trait]
impl UserRepository for SeaOrmUserRepository {
    async fn find_all(&self) -> Result<Vec<users::Model>, sea_orm::DbErr> {
        users::Entity::find().all(&self.db).await
    }

    async fn find_by_id(&self, id: i32) -> Result<Option<users::Model>, sea_orm::DbErr> {
        users::Entity::find_by_id(id).one(&self.db).await
    }

    async fn find_by_email(&self, email: &str) -> Result<Option<users::Model>, sea_orm::DbErr> {
        users::Entity::find()
            .filter(users::Column::Email.eq(email))
            .one(&self.db)
            .await
    }

    async fn create(
        &self,
        firstname: String,
        lastname: String,
        email: String,
        password_hash: String,
    ) -> Result<users::Model, sea_orm::DbErr> {
        
        

        let user = users::ActiveModel {
            firstname: Set(firstname),
            lastname: Set(lastname),
            email: Set(email),
            password_hash: Set(password_hash),
            ..Default::default()
        };

        user.insert(&self.db).await
    }

    async fn update(&self, user: users::ActiveModel) -> Result<users::Model, sea_orm::DbErr> {
        user.update(&self.db).await
    }

    async fn delete(&self, id: i32) -> Result<(), sea_orm::DbErr> {
        users::Entity::delete_by_id(id).exec(&self.db).await?;

        Ok(())
    }
}
