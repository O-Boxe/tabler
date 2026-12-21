use async_trait::async_trait;
use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, DatabaseTransaction, EntityTrait, QueryFilter,
};
use uuid::Uuid;

use crate::{
    entities::{roles, table_roles},
    error::AppError,
    roles::dto::TableRoleRequest,
};

#[async_trait]
pub trait RoleRepository {
    fn db(&self) -> &DatabaseConnection;

    async fn find_all(&self) -> Result<Vec<roles::Model>, sea_orm::DbErr>;

    async fn find_table_role_by_role_uuid(
        &self,
        transaction: Option<&DatabaseTransaction>,
        uuid: Uuid,
    ) -> Result<Vec<table_roles::Model>, sea_orm::DbErr>;

    async fn find_by_uuid(&self, uuid: Uuid) -> Result<Option<roles::Model>, sea_orm::DbErr>;

    async fn create(
        &self,
        transaction: &DatabaseTransaction,
        table_uuid: Option<Uuid>,
        name: String,
        normalized_name: String,
        slug: String,
        table_roles: Vec<TableRoleRequest>,
    ) -> Result<roles::Model, sea_orm::DbErr>;

    async fn update(
        &self,
        transaction: &DatabaseTransaction,
        role: roles::ActiveModel,
    ) -> Result<roles::Model, sea_orm::DbErr>;

    async fn delete(&self, uuid: Uuid) -> Result<(), sea_orm::DbErr>;

    async fn delete_table_roles_by_role_uuid(
        &self,
        transaction: &DatabaseTransaction,
        role_uuid: Uuid,
    ) -> Result<(), sea_orm::DbErr>;

    async fn create_table_roles(
        &self,
        transaction: &DatabaseTransaction,
        role_uuid: Uuid,
        table_roles: Vec<TableRoleRequest>,
    ) -> Result<(), sea_orm::DbErr>;
}

#[derive(Clone)]
pub struct SeaOrmRoleRepository {
    db: DatabaseConnection,
}

impl SeaOrmRoleRepository {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }
}

#[async_trait]
impl RoleRepository for SeaOrmRoleRepository {
    fn db(&self) -> &DatabaseConnection {
        &self.db
    }

    async fn find_all(&self) -> Result<Vec<roles::Model>, sea_orm::DbErr> {
        roles::Entity::find().all(&self.db).await
    }

    async fn find_by_uuid(&self, uuid: Uuid) -> Result<Option<roles::Model>, sea_orm::DbErr> {
        roles::Entity::find_by_id(uuid).one(&self.db).await
    }

    async fn find_table_role_by_role_uuid(
        &self,
        transaction: Option<&DatabaseTransaction>,
        uuid: Uuid,
    ) -> Result<Vec<table_roles::Model>, sea_orm::DbErr> {
        if let Some(tr) = transaction {
            return table_roles::Entity::find()
                .filter(table_roles::Column::RoleUuid.eq(uuid))
                .all(&self.db)
                .await;
        }

        table_roles::Entity::find()
            .filter(table_roles::Column::RoleUuid.eq(uuid))
            .all(&self.db)
            .await
    }

    async fn create(
        &self,
        transaction: &DatabaseTransaction,
        table_uuid: Option<Uuid>,
        name: String,
        normalized_name: String,
        slug: String,
        table_roles: Vec<TableRoleRequest>,
    ) -> Result<roles::Model, sea_orm::DbErr> {
        let now = Utc::now().fixed_offset();

        let role = roles::ActiveModel {
            uuid: Set(Uuid::new_v4()),
            table_uuid: Set(table_uuid),
            name: Set(name),
            normalized_name: Set(normalized_name),
            slug: Set(slug),
            updated_at: Set(now),
            created_at: Set(now),
            ..Default::default()
        };

        let new_role = role.insert(transaction).await?;

        let new_role_uuid = new_role.uuid;

        for table_role in table_roles {
            let new_table_role = table_roles::ActiveModel {
                role_uuid: Set(new_role_uuid),
                table_uuid: Set(table_role.table_uuid),
                read: Set(table_role.record_permissions.read),
                create: Set(table_role.record_permissions.create),
                update: Set(table_role.record_permissions.update),
                delete: Set(table_role.record_permissions.delete),
                edit_general_settings: Set(table_role.table_permissions.edit_general_settings),
                edit_relation_settings: Set(table_role.table_permissions.edit_relation_settings),
                clear_records: Set(table_role.table_permissions.clear_records),
                clear_column: Set(table_role.table_permissions.clear_column),
                delete_table: Set(table_role.table_permissions.delete_table),
                record_filters: Set(table_role.record_filters),
                ..Default::default()
            };

            new_table_role.insert(transaction).await?;
        }

        Ok(new_role)
    }

    async fn update(
        &self,
        transaction: &DatabaseTransaction,
        role: roles::ActiveModel,
    ) -> Result<roles::Model, sea_orm::DbErr> {
        role.update(transaction).await
    }

    async fn delete(&self, uuid: Uuid) -> Result<(), sea_orm::DbErr> {
        roles::Entity::delete_by_id(uuid).exec(&self.db).await?;

        Ok(())
    }

    async fn delete_table_roles_by_role_uuid(
        &self,
        transaction: &DatabaseTransaction,
        role_uuid: Uuid,
    ) -> Result<(), sea_orm::DbErr> {
        table_roles::Entity::delete_many()
            .filter(table_roles::Column::RoleUuid.eq(role_uuid))
            .exec(transaction)
            .await?;

            Ok(())
    }

    async fn create_table_roles(
        &self,
        transaction: &DatabaseTransaction,
        role_uuid: Uuid,
        table_roles: Vec<TableRoleRequest>,
    ) -> Result<(), sea_orm::DbErr> {
        for table_role in table_roles {
            let model = table_roles::ActiveModel {
                role_uuid: Set(role_uuid),
                table_uuid: Set(table_role.table_uuid),

                read: Set(table_role.record_permissions.read),
                create: Set(table_role.record_permissions.create),
                update: Set(table_role.record_permissions.update),
                delete: Set(table_role.record_permissions.delete),

                edit_general_settings: Set(table_role.table_permissions.edit_general_settings),
                edit_relation_settings: Set(table_role.table_permissions.edit_relation_settings),
                clear_records: Set(table_role.table_permissions.clear_records),
                clear_column: Set(table_role.table_permissions.clear_column),
                delete_table: Set(table_role.table_permissions.delete_table),

                record_filters: Set(table_role.record_filters),

                ..Default::default()
            };

            model.insert(transaction).await?;
        }

        Ok(())
    }
}
