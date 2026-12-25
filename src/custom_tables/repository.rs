use async_trait::async_trait;
use chrono::Utc;
use sea_orm::{ActiveModelTrait, ColumnTrait, Condition, DatabaseConnection, DatabaseTransaction, EntityTrait, QueryFilter, QueryOrder, Set};
use uuid::Uuid;

use crate::entities::{custom_table_fields, custom_tables};

#[async_trait]
pub trait CustomTableRepository {
    fn db(&self) -> &DatabaseConnection;

    async fn list_tables(&self) -> Result<Vec<custom_tables::Model>, sea_orm::DbErr>;

    async fn table_exists_by_slug_or_normalized_name(
        &self,
        transaction: Option<&DatabaseTransaction>,
        slug: &str,
        normalized_name: &str,
    ) -> Result<bool, sea_orm::DbErr>;

    async fn field_exists_by_normalized_name(
        &self,
        transaction: Option<&DatabaseTransaction>,
        table_uuid: Uuid,
        normalized_name: &str,
    ) -> Result<bool, sea_orm::DbErr>;

    async fn find_table_by_uuid(
        &self,
        uuid: Uuid,
    ) -> Result<Option<custom_tables::Model>, sea_orm::DbErr>;

    async fn find_table_by_uuid_in_tx(
        &self,
        transaction: &DatabaseTransaction,
        uuid: Uuid,
    ) -> Result<Option<custom_tables::Model>, sea_orm::DbErr>;

    async fn create_table(
        &self,
        transaction: Option<&DatabaseTransaction>,
        plural_name: String,
        singular_name: String,
        symbol: String,
        normalized_name: String,
        slug: String,
    ) -> Result<custom_tables::Model, sea_orm::DbErr>;

    async fn update_table(
        &self,
        transaction: Option<&DatabaseTransaction>,
        model: custom_tables::Model,
        plural_name: Option<String>,
        singular_name: Option<String>,
        symbol: Option<String>,
        normalized_name: Option<String>,
        slug: Option<String>,
    ) -> Result<custom_tables::Model, sea_orm::DbErr>;

    async fn update_relation_metadata(
        &self,
        transaction: Option<&DatabaseTransaction>,
        model: custom_tables::Model,
        relation_display_fields: Option<serde_json::Value>,
        relation_filter_fields: Option<serde_json::Value>,
    ) -> Result<custom_tables::Model, sea_orm::DbErr>;

    async fn delete_table(&self, uuid: Uuid) -> Result<(), sea_orm::DbErr>;

    async fn list_fields_by_table_uuid(
        &self,
        table_uuid: Uuid,
    ) -> Result<Vec<custom_table_fields::Model>, sea_orm::DbErr>;

    async fn list_fields_by_table_uuid_in_tx(
        &self,
        transaction: &DatabaseTransaction,
        table_uuid: Uuid,
    ) -> Result<Vec<custom_table_fields::Model>, sea_orm::DbErr>;

    async fn find_field_by_uuid(
        &self,
        uuid: Uuid,
    ) -> Result<Option<custom_table_fields::Model>, sea_orm::DbErr>;

    async fn find_field_by_uuid_in_tx(
        &self,
        transaction: &DatabaseTransaction,
        uuid: Uuid,
    ) -> Result<Option<custom_table_fields::Model>, sea_orm::DbErr>;

    async fn create_field(
        &self,
        transaction: Option<&DatabaseTransaction>,
        table_uuid: Uuid,
        name: String,
        normalized_name: String,
        field_type: String,
        is_unique: bool,
        is_required: bool,
        props: serde_json::Value,
    ) -> Result<custom_table_fields::Model, sea_orm::DbErr>;

    async fn update_field(
        &self,
        transaction: Option<&DatabaseTransaction>,
        field: custom_table_fields::Model,
        name: Option<String>,
        normalized_name: Option<String>,
        field_type: Option<String>,
        is_unique: Option<bool>,
        is_required: Option<bool>,
        props: Option<serde_json::Value>,
    ) -> Result<custom_table_fields::Model, sea_orm::DbErr>;

    async fn delete_field(
        &self,
        transaction: &DatabaseTransaction,
        uuid: Uuid,
    ) -> Result<(), sea_orm::DbErr>;
}

#[derive(Clone)]
pub struct SeaOrmCustomTableRepository {
    db: DatabaseConnection,
}

impl SeaOrmCustomTableRepository {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }
}

#[async_trait]
impl CustomTableRepository for SeaOrmCustomTableRepository {
    fn db(&self) -> &DatabaseConnection {
        &self.db
    }

    async fn list_tables(&self) -> Result<Vec<custom_tables::Model>, sea_orm::DbErr> {
        custom_tables::Entity::find().all(&self.db).await
    }

    async fn table_exists_by_slug_or_normalized_name(
        &self,
        transaction: Option<&DatabaseTransaction>,
        slug: &str,
        normalized_name: &str,
    ) -> Result<bool, sea_orm::DbErr> {
        let query = custom_tables::Entity::find().filter(
            Condition::any()
                .add(custom_tables::Column::Slug.eq(slug))
                .add(custom_tables::Column::NormalizedName.eq(normalized_name)),
        );

        let existing = match transaction {
            Some(tx) => query.one(tx).await?,
            None => query.one(&self.db).await?,
        };

        Ok(existing.is_some())
    }

    async fn field_exists_by_normalized_name(
        &self,
        transaction: Option<&DatabaseTransaction>,
        table_uuid: Uuid,
        normalized_name: &str,
    ) -> Result<bool, sea_orm::DbErr> {
        let query = custom_table_fields::Entity::find()
            .filter(custom_table_fields::Column::TableUuid.eq(table_uuid))
            .filter(custom_table_fields::Column::NormalizedName.eq(normalized_name));

        let existing = match transaction {
            Some(tx) => query.one(tx).await?,
            None => query.one(&self.db).await?,
        };

        Ok(existing.is_some())
    }

    async fn find_table_by_uuid(
        &self,
        uuid: Uuid,
    ) -> Result<Option<custom_tables::Model>, sea_orm::DbErr> {
        custom_tables::Entity::find_by_id(uuid).one(&self.db).await
    }

    async fn find_table_by_uuid_in_tx(
        &self,
        transaction: &DatabaseTransaction,
        uuid: Uuid,
    ) -> Result<Option<custom_tables::Model>, sea_orm::DbErr> {
        custom_tables::Entity::find_by_id(uuid).one(transaction).await
    }

    async fn create_table(
        &self,
        transaction: Option<&DatabaseTransaction>,
        plural_name: String,
        singular_name: String,
        symbol: String,
        normalized_name: String,
        slug: String,
    ) -> Result<custom_tables::Model, sea_orm::DbErr> {
        let now = Utc::now().fixed_offset();

        let model = custom_tables::ActiveModel {
            uuid: Set(Uuid::new_v4()),
            plural_name: Set(plural_name),
            singular_name: Set(singular_name),
            normalized_name: Set(normalized_name),
            slug: Set(slug),
            symbol: Set(symbol),
            relation_display_fields: Set(None),
            relation_filter_fields: Set(None),
            created_at: Set(now),
            updated_at: Set(now),
        };

        match transaction {
            Some(tx) => model.insert(tx).await,
            None => model.insert(&self.db).await,
        }
    }

    async fn update_table(
        &self,
        transaction: Option<&DatabaseTransaction>,
        model: custom_tables::Model,
        plural_name: Option<String>,
        singular_name: Option<String>,
        symbol: Option<String>,
        normalized_name: Option<String>,
        slug: Option<String>,
    ) -> Result<custom_tables::Model, sea_orm::DbErr> {
        let mut active: custom_tables::ActiveModel = model.into();
        let now = Utc::now().fixed_offset();

        if let Some(value) = plural_name {
            active.plural_name = Set(value);
        }
        if let Some(value) = singular_name {
            active.singular_name = Set(value);
        }
        if let Some(value) = symbol {
            active.symbol = Set(value);
        }
        if let Some(value) = normalized_name {
            active.normalized_name = Set(value);
        }
        if let Some(value) = slug {
            active.slug = Set(value);
        }

        active.updated_at = Set(now);
        match transaction {
            Some(tx) => active.update(tx).await,
            None => active.update(&self.db).await,
        }
    }

    async fn update_relation_metadata(
        &self,
        transaction: Option<&DatabaseTransaction>,
        model: custom_tables::Model,
        relation_display_fields: Option<serde_json::Value>,
        relation_filter_fields: Option<serde_json::Value>,
    ) -> Result<custom_tables::Model, sea_orm::DbErr> {
        let mut active: custom_tables::ActiveModel = model.into();
        active.relation_display_fields = Set(relation_display_fields);
        active.relation_filter_fields = Set(relation_filter_fields);
        active.updated_at = Set(Utc::now().fixed_offset());
        match transaction {
            Some(tx) => active.update(tx).await,
            None => active.update(&self.db).await,
        }
    }

    async fn delete_table(&self, uuid: Uuid) -> Result<(), sea_orm::DbErr> {
        custom_table_fields::Entity::delete_many()
            .filter(custom_table_fields::Column::TableUuid.eq(uuid))
            .exec(&self.db)
            .await?;

        custom_tables::Entity::delete_by_id(uuid)
            .exec(&self.db)
            .await?;

        Ok(())
    }

    async fn list_fields_by_table_uuid(
        &self,
        table_uuid: Uuid,
    ) -> Result<Vec<custom_table_fields::Model>, sea_orm::DbErr> {
        custom_table_fields::Entity::find()
            .filter(custom_table_fields::Column::TableUuid.eq(table_uuid))
            .order_by_asc(custom_table_fields::Column::CreatedAt)
            .order_by_asc(custom_table_fields::Column::Uuid)
            .all(&self.db)
            .await
    }

    async fn list_fields_by_table_uuid_in_tx(
        &self,
        transaction: &DatabaseTransaction,
        table_uuid: Uuid,
    ) -> Result<Vec<custom_table_fields::Model>, sea_orm::DbErr> {
        custom_table_fields::Entity::find()
            .filter(custom_table_fields::Column::TableUuid.eq(table_uuid))
            .order_by_asc(custom_table_fields::Column::CreatedAt)
            .order_by_asc(custom_table_fields::Column::Uuid)
            .all(transaction)
            .await
    }

    async fn find_field_by_uuid(
        &self,
        uuid: Uuid,
    ) -> Result<Option<custom_table_fields::Model>, sea_orm::DbErr> {
        custom_table_fields::Entity::find_by_id(uuid).one(&self.db).await
    }

    async fn find_field_by_uuid_in_tx(
        &self,
        transaction: &DatabaseTransaction,
        uuid: Uuid,
    ) -> Result<Option<custom_table_fields::Model>, sea_orm::DbErr> {
        custom_table_fields::Entity::find_by_id(uuid).one(transaction).await
    }

    async fn create_field(
        &self,
        transaction: Option<&DatabaseTransaction>,
        table_uuid: Uuid,
        name: String,
        normalized_name: String,
        field_type: String,
        is_unique: bool,
        is_required: bool,
        props: serde_json::Value,
    ) -> Result<custom_table_fields::Model, sea_orm::DbErr> {
        let now = Utc::now().fixed_offset();

        let model = custom_table_fields::ActiveModel {
            uuid: Set(Uuid::new_v4()),
            table_uuid: Set(table_uuid),
            name: Set(name),
            normalized_name: Set(normalized_name),
            r#type: Set(field_type),
            is_unique: Set(is_unique),
            is_required: Set(is_required),
            props: Set(props),
            created_at: Set(now),
            updated_at: Set(now),
        };

        match transaction {
            Some(tx) => model.insert(tx).await,
            None => model.insert(&self.db).await,
        }
    }

    async fn update_field(
        &self,
        transaction: Option<&DatabaseTransaction>,
        field: custom_table_fields::Model,
        name: Option<String>,
        normalized_name: Option<String>,
        field_type: Option<String>,
        is_unique: Option<bool>,
        is_required: Option<bool>,
        props: Option<serde_json::Value>,
    ) -> Result<custom_table_fields::Model, sea_orm::DbErr> {
        let mut active: custom_table_fields::ActiveModel = field.into();
        let now = Utc::now().fixed_offset();

        if let Some(value) = name {
            active.name = Set(value);
        }
        if let Some(value) = normalized_name {
            active.normalized_name = Set(value);
        }
        if let Some(value) = field_type {
            active.r#type = Set(value);
        }
        if let Some(value) = is_unique {
            active.is_unique = Set(value);
        }
        if let Some(value) = is_required {
            active.is_required = Set(value);
        }
        if let Some(value) = props {
            active.props = Set(value);
        }

        active.updated_at = Set(now);

        match transaction {
            Some(tx) => active.update(tx).await,
            None => active.update(&self.db).await,
        }
    }

    async fn delete_field(
        &self,
        transaction: &DatabaseTransaction,
        uuid: Uuid,
    ) -> Result<(), sea_orm::DbErr> {
        custom_table_fields::Entity::delete_by_id(uuid)
            .exec(transaction)
            .await?;

        Ok(())
    }
}
