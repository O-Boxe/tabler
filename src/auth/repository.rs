use sea_orm::{ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::entities::{sessions, users};

#[async_trait]
pub trait AuthRepository {
    async fn find_user_by_email(&self, email: &str)
        -> Result<Option<users::Model>, sea_orm::DbErr>;

    async fn find_user_by_id(&self, id: i32)
        -> Result<Option<users::Model>, sea_orm::DbErr>;

    async fn create_session(
        &self,
        session: sessions::ActiveModel,
    ) -> Result<sessions::Model, sea_orm::DbErr>;

    async fn find_session_by_refresh_token(
        &self,
        refresh_token: &str,
    ) -> Result<Option<sessions::Model>, sea_orm::DbErr>;
    async fn find_session_by_access_token(
        &self,
        access_token: &str,
    ) -> Result<Option<sessions::Model>, sea_orm::DbErr>;
    async fn update_session(
        &self,
        session: sessions::ActiveModel,
    ) -> Result<sessions::Model, sea_orm::DbErr>;
    async fn revoke_session(&self, session_id: Uuid) -> Result<(), sea_orm::DbErr>;
}

#[derive(Clone)]
pub struct SeaOrmAuthRepository {
    db: DatabaseConnection,
}

impl SeaOrmAuthRepository {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }
}

#[async_trait]
impl AuthRepository for SeaOrmAuthRepository {
    async fn find_user_by_email(
        &self,
        email: &str,
    ) -> Result<Option<users::Model>, sea_orm::DbErr> {
        users::Entity::find()
            .filter(users::Column::Email.eq(email))
            .one(&self.db)
            .await
    }

    async fn find_user_by_id(
        &self,
        id: i32,
    ) -> Result<Option<users::Model>, sea_orm::DbErr> {
        users::Entity::find()
            .filter(users::Column::Id.eq(id))
            .one(&self.db)
            .await
    }

    async fn create_session(
        &self,
        session: sessions::ActiveModel,
    ) -> Result<sessions::Model, sea_orm::DbErr> {
        session.insert(&self.db).await
    }

    async fn find_session_by_refresh_token(
        &self,
        refresh_token: &str,
    ) -> Result<Option<sessions::Model>, sea_orm::DbErr> {
        sessions::Entity::find()
            .filter(sessions::Column::RefreshToken.eq(refresh_token))
            .one(&self.db)
            .await
    }

    async fn find_session_by_access_token(
        &self,
        access_token: &str,
    ) -> Result<Option<sessions::Model>, sea_orm::DbErr> {
        sessions::Entity::find()
            .filter(sessions::Column::AccessToken.eq(access_token))
            .one(&self.db)
            .await
    }


    async fn update_session(
        &self,
        session: sessions::ActiveModel,
    ) -> Result<sessions::Model, sea_orm::DbErr> {
        session.update(&self.db).await
    }

    async fn revoke_session(&self, session_id: Uuid) -> Result<(), sea_orm::DbErr> {
        let Some(session) = sessions::Entity::find_by_id(session_id)
            .one(&self.db)
            .await?
        else {
            return Ok(());
        };

        let mut session: sessions::ActiveModel = session.into();

        session.revoked_at = Set(Some(chrono::Utc::now().into()));

        session.update(&self.db).await?;

        Ok(())
    }
}
