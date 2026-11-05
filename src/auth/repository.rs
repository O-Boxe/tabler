use async_trait::async_trait;
use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseConnection, DbErr, EntityTrait, QueryFilter,
    sea_query::Expr,
};
use uuid::Uuid;

use crate::entities::{sessions, users};

#[async_trait]
pub trait AuthRepository {
    async fn find_user_by_email(&self, email: &str) -> Result<Option<users::Model>, DbErr>;

    async fn find_user_by_id(&self, id: i32) -> Result<Option<users::Model>, DbErr>;

    async fn create_session(&self, session: sessions::ActiveModel)
    -> Result<sessions::Model, DbErr>;

    async fn find_session_by_id(&self, id: Uuid) -> Result<Option<sessions::Model>, DbErr>;

    /// Retrouve la session dont le refresh token courant a ce hash (SHA-256 hex).
    async fn find_session_by_refresh_hash(
        &self,
        hash: &str,
    ) -> Result<Option<sessions::Model>, DbErr>;

    /// Retrouve la session dont l'ancien refresh token (avant rotation) a ce hash.
    /// Sert à détecter la réutilisation d'un token déjà roté.
    async fn find_session_by_previous_refresh_hash(
        &self,
        hash: &str,
    ) -> Result<Option<sessions::Model>, DbErr>;

    async fn update_session(&self, session: sessions::ActiveModel)
    -> Result<sessions::Model, DbErr>;

    async fn revoke_session(&self, session_id: Uuid) -> Result<(), DbErr>;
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
    async fn find_user_by_email(&self, email: &str) -> Result<Option<users::Model>, DbErr> {
        users::Entity::find()
            .filter(users::Column::Email.eq(email))
            .one(&self.db)
            .await
    }

    async fn find_user_by_id(&self, id: i32) -> Result<Option<users::Model>, DbErr> {
        users::Entity::find_by_id(id).one(&self.db).await
    }

    async fn create_session(
        &self,
        session: sessions::ActiveModel,
    ) -> Result<sessions::Model, DbErr> {
        session.insert(&self.db).await
    }

    async fn find_session_by_id(&self, id: Uuid) -> Result<Option<sessions::Model>, DbErr> {
        sessions::Entity::find_by_id(id).one(&self.db).await
    }

    async fn find_session_by_refresh_hash(
        &self,
        hash: &str,
    ) -> Result<Option<sessions::Model>, DbErr> {
        sessions::Entity::find()
            .filter(sessions::Column::RefreshTokenHash.eq(hash))
            .one(&self.db)
            .await
    }

    async fn find_session_by_previous_refresh_hash(
        &self,
        hash: &str,
    ) -> Result<Option<sessions::Model>, DbErr> {
        sessions::Entity::find()
            .filter(sessions::Column::PreviousRefreshTokenHash.eq(hash))
            .one(&self.db)
            .await
    }

    async fn update_session(
        &self,
        session: sessions::ActiveModel,
    ) -> Result<sessions::Model, DbErr> {
        session.update(&self.db).await
    }

    async fn revoke_session(&self, session_id: Uuid) -> Result<(), DbErr> {
        let now = Utc::now().fixed_offset();

        // Un seul UPDATE, sans SELECT préalable. Idempotent : une session
        // déjà révoquée garde sa date de révocation d'origine.
        sessions::Entity::update_many()
            .col_expr(sessions::Column::RevokedAt, Expr::value(now))
            .col_expr(sessions::Column::UpdatedAt, Expr::value(now))
            .filter(sessions::Column::Id.eq(session_id))
            .filter(sessions::Column::RevokedAt.is_null())
            .exec(&self.db)
            .await?;

        Ok(())
    }
}