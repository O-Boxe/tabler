use async_trait::async_trait;
use chrono::Utc;
use sea_orm::{ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, DatabaseTransaction, EntityTrait, QueryFilter};
use uuid::Uuid;

use crate::entities::portal_access;

#[async_trait]
pub trait PortalAccessRepository {
    fn db(&self) -> &DatabaseConnection;
    async fn find_all(&self) -> Result<Vec<portal_access::Model>, sea_orm::DbErr>;
    async fn find_by_table_uuid(&self, table_uuid: Uuid) -> Result<Option<portal_access::Model>, sea_orm::DbErr>;
    async fn find_by_table_slug(&self, slug: &str) -> Result<Option<portal_access::Model>, sea_orm::DbErr>;
    async fn create(
        &self,
        table_uuid: Uuid,
        login_field_uuid: Uuid,
        firstname_field_uuid: Uuid,
        lastname_field_uuid: Uuid,
        email_field_uuid: Uuid,
        role_field_uuid: Uuid,
        access_field_uuid: Uuid,
    ) -> Result<portal_access::Model, sea_orm::DbErr>;
    async fn create_in_transaction(&self, payload: crate::portal_access::dto::SavePortalAccessRequest, transaction: &DatabaseTransaction) -> Result<portal_access::Model, sea_orm::DbErr>;
    async fn update(
        &self,
        model: portal_access::Model,
        login_field_uuid: Uuid,
        firstname_field_uuid: Uuid,
        lastname_field_uuid: Uuid,
        email_field_uuid: Uuid,
        role_field_uuid: Uuid,
        access_field_uuid: Uuid,
    ) -> Result<portal_access::Model, sea_orm::DbErr>;
    async fn delete(&self, uuid: Uuid) -> Result<(), sea_orm::DbErr>;
}

#[derive(Clone)]
pub struct SeaOrmPortalAccessRepository {
    db: DatabaseConnection,
}

impl SeaOrmPortalAccessRepository {
    pub fn new(db: DatabaseConnection) -> Self { Self { db } }
}

#[async_trait]
impl PortalAccessRepository for SeaOrmPortalAccessRepository {
    fn db(&self) -> &DatabaseConnection { &self.db }

    async fn find_all(&self) -> Result<Vec<portal_access::Model>, sea_orm::DbErr> {
        portal_access::Entity::find()
            .all(&self.db)
            .await
    }
    async fn find_by_table_uuid(&self, table_uuid: Uuid) -> Result<Option<portal_access::Model>, sea_orm::DbErr> {
        portal_access::Entity::find()
            .filter(portal_access::Column::TableUuid.eq(table_uuid))
            .one(&self.db)
            .await
    }

    async fn find_by_table_slug(&self, slug: &str) -> Result<Option<portal_access::Model>, sea_orm::DbErr> {
        let table = crate::entities::custom_tables::Entity::find()
            .filter(crate::entities::custom_tables::Column::Slug.eq(slug))
            .one(&self.db)
            .await?;

        let Some(table) = table else {
            return Ok(None);
        };

        portal_access::Entity::find()
            .filter(portal_access::Column::TableUuid.eq(table.uuid))
            .one(&self.db)
            .await
    }

    async fn create(
        &self,
        table_uuid: Uuid,
        login_field_uuid: Uuid,
        firstname_field_uuid: Uuid,
        lastname_field_uuid: Uuid,
        email_field_uuid: Uuid,
        role_field_uuid: Uuid,
        access_field_uuid: Uuid,
    ) -> Result<portal_access::Model, sea_orm::DbErr> {
        let now = Utc::now().fixed_offset();
        portal_access::ActiveModel {
            uuid: Set(Uuid::new_v4()),
            table_uuid: Set(table_uuid),
            login_field_uuid: Set(login_field_uuid),
            firstname_field_uuid: Set(firstname_field_uuid),
            lastname_field_uuid: Set(lastname_field_uuid),
            email_field_uuid: Set(email_field_uuid),
            role_field_uuid: Set(role_field_uuid),
            access_field_uuid: Set(access_field_uuid),
            created_at: Set(now),
            updated_at: Set(now),
        }.insert(&self.db).await
    }

    async fn create_in_transaction(&self, payload: crate::portal_access::dto::SavePortalAccessRequest, transaction: &DatabaseTransaction) -> Result<portal_access::Model, sea_orm::DbErr> {
        let now = Utc::now().fixed_offset();
        portal_access::ActiveModel {
            uuid: Set(Uuid::new_v4()),
            table_uuid: Set(payload.table_uuid),
            login_field_uuid: Set(payload.login_field_uuid),
            firstname_field_uuid: Set(payload.firstname_field_uuid),
            lastname_field_uuid: Set(payload.lastname_field_uuid),
            email_field_uuid: Set(payload.email_field_uuid),
            role_field_uuid: Set(payload.role_field_uuid),
            access_field_uuid: Set(payload.access_field_uuid),
            created_at: Set(now),
            updated_at: Set(now),
        }.insert(transaction).await
    }

    async fn update(
        &self,
        model: portal_access::Model,
        login_field_uuid: Uuid,
        firstname_field_uuid: Uuid,
        lastname_field_uuid: Uuid,
        email_field_uuid: Uuid,
        role_field_uuid: Uuid,
        access_field_uuid: Uuid,
    ) -> Result<portal_access::Model, sea_orm::DbErr> {
        let mut active: portal_access::ActiveModel = model.into();
        active.login_field_uuid = Set(login_field_uuid);
        active.firstname_field_uuid = Set(firstname_field_uuid);
        active.lastname_field_uuid = Set(lastname_field_uuid);
        active.email_field_uuid = Set(email_field_uuid);
        active.role_field_uuid = Set(role_field_uuid);
        active.access_field_uuid = Set(access_field_uuid);
        active.updated_at = Set(Utc::now().fixed_offset());
        active.update(&self.db).await
    }

    async fn delete(&self, uuid: Uuid) -> Result<(), sea_orm::DbErr> {
        portal_access::Entity::delete_by_id(uuid).exec(&self.db).await?;
        Ok(())
    }
}
