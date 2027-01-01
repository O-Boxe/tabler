use crate::{
    custom_tables::{
        dto::{
            CreateCustomFieldRequest, CreateCustomTableRequest, CustomFieldResponse,
            CustomTableResponse, UpdateCustomTableRelationMetadataRequest,
            UpdateCustomTableRequest,
        },
        field_type::{FieldLifecycleEvent, FieldType, FieldTypeRegistry},
        field_types::relation_multiple::configured_line_management_field_uuids,
        repository::CustomTableRepository,
    },
    entities::{custom_table_fields, custom_table_views},
    error::AppError,
    custom_tables::views::{layout_references_field, validate_layout},
};
use sea_orm::{
    sqlx, ColumnTrait, ConnectionTrait, DatabaseBackend, DatabaseTransaction, DbErr, EntityTrait,
    QueryFilter, RuntimeErr, SqlxError, Statement, TransactionTrait,
};
use std::collections::HashSet;
use std::ops::Deref;

use std::{fmt::format, str::FromStr};
use uuid::Uuid;

#[derive(Clone)]
pub struct CustomTableService<R> {
    repository: R,
}

impl<R> CustomTableService<R>
where
    R: CustomTableRepository,
{
    pub fn new(repository: R) -> Self {
        Self { repository }
    }

    pub async fn table_exists_by_slug_or_normalized_name(
        &self,
        transaction: Option<&DatabaseTransaction>,
        slug: &str,
        normalized_name: &str,
    ) -> Result<bool, AppError> {
        self.repository
            .table_exists_by_slug_or_normalized_name(transaction, slug, normalized_name)
            .await
            .map_err(AppError::from)
    }

    pub async fn field_exists_by_normalized_name(
        &self,
        transaction: Option<&DatabaseTransaction>,
        table_uuid: Uuid,
        normalized_name: &str,
    ) -> Result<bool, AppError> {
        self.repository
            .field_exists_by_normalized_name(transaction, table_uuid, normalized_name)
            .await
            .map_err(AppError::from)
    }

    pub async fn list_tables(&self) -> Result<Vec<CustomTableResponse>, AppError> {
        let tables = self.repository.list_tables().await?;

        Ok(tables.into_iter().map(CustomTableResponse::from).collect())
    }

    pub async fn list_tables_with_fields(&self) -> Result<Vec<CustomTableResponse>, AppError> {
        let tables = self.repository.list_tables().await?;

        let mut result = Vec::with_capacity(tables.len());

        for table in tables {
            let custom_fields = self.list_fields_by_table_uuid(table.uuid).await?;

            result.push(CustomTableResponse {
                uuid: table.uuid,
                plural_name: table.plural_name,
                singular_name: table.singular_name,
                normalized_name: table.normalized_name,
                slug: table.slug,
                symbol: table.symbol,
                relation_display_fields: table.relation_display_fields,
                relation_filter_fields: table.relation_filter_fields,
                custom_fields: Some(custom_fields),
                created_at: table.created_at,
                updated_at: table.updated_at,
            });
        }

        Ok(result)
    }

    pub async fn get_table(&self, uuid: uuid::Uuid) -> Result<CustomTableResponse, AppError> {
        let table = self
            .repository
            .find_table_by_uuid(uuid)
            .await?
            .ok_or(AppError::Validation(format!("table {} not found", uuid)))?;

        Ok(table.into())
    }

    pub async fn get_field(&self, uuid: Uuid) -> Result<CustomFieldResponse, AppError> {
        let field = self.repository.find_field_by_uuid(uuid).await?
            .ok_or(AppError::Validation(format!("field {} not found", uuid)))?;
        Ok(field.into())
    }

    pub async fn find_table_with_fields(
        &self,
        uuid: Uuid,
    ) -> Result<Option<CustomTableResponse>, AppError> {
        let Some(table) = self.repository.find_table_by_uuid(uuid).await? else {
            return Ok(None);
        };
        let fields = self.repository.list_fields_by_table_uuid(uuid).await?;
        Ok(Some(CustomTableResponse {
            uuid: table.uuid,
            plural_name: table.plural_name,
            singular_name: table.singular_name,
            normalized_name: table.normalized_name,
            slug: table.slug,
            symbol: table.symbol,
            relation_display_fields: table.relation_display_fields,
            relation_filter_fields: table.relation_filter_fields,
            custom_fields: Some(fields.into_iter().map(CustomFieldResponse::from).collect()),
            created_at: table.created_at,
            updated_at: table.updated_at,
        }))
    }

    pub async fn find_field(&self, uuid: Uuid) -> Result<Option<CustomFieldResponse>, AppError> {
        Ok(self.repository.find_field_by_uuid(uuid).await?.map(Into::into))
    }

    pub async fn get_table_with_fields(
        &self,
        uuid: uuid::Uuid,
    ) -> Result<CustomTableResponse, AppError> {
        let table = self
            .repository
            .find_table_by_uuid(uuid)
            .await?
            .ok_or(AppError::Validation(format!("table {} not found", uuid)))?;

        let custom_table_fields: CustomTableResponse = CustomTableResponse {
            uuid: table.uuid,
            plural_name: table.plural_name,
            singular_name: table.singular_name,
            normalized_name: table.normalized_name,
            slug: table.slug,
            symbol: table.symbol,
            relation_display_fields: table.relation_display_fields,
            relation_filter_fields: table.relation_filter_fields,
            custom_fields: Some(self.list_fields_by_table_uuid(table.uuid).await?),
            created_at: table.created_at,
            updated_at: table.updated_at,
        };

        Ok(custom_table_fields)
    }

    pub async fn create_table(
        &self,
        payload: CreateCustomTableRequest,
    ) -> Result<CustomTableResponse, AppError> {
        let plural_name = payload.plural_name.trim();
        let singular_name = payload.singular_name.trim();

        if plural_name.is_empty() || singular_name.is_empty() {
            return Err(AppError::Validation(
                "plural_name and singular_name are required".to_string(),
            ));
        }

        let normalized_name = normalize_name(plural_name);
        let slug = slugify(&normalized_name);

        if self.table_exists_by_slug_or_normalized_name(None, &slug, &normalized_name).await? {
            return Err(AppError::Validation(format!(
                "a table with normalized_name '{}' or slug '{}' already exists",
                normalized_name, slug
            )));
        }

        let table = self
            .repository
            .create_table(
                None,
                plural_name.to_string(),
                singular_name.to_string(),
                payload.symbol.trim().to_string(),
                normalized_name,
                slug,
            )
            .await?;

        self.create_physical_table_for_custom_table(&table).await?;

        let id_field = self
            .create_field(
                table.uuid,
                CreateCustomFieldRequest {
                    name: "id".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Id,
                    is_unique: Some(true),
                    is_required: Some(true),
                    props: None,
                },
            )
            .await?;

        let _ = id_field;

        Ok(table.into())
    }

    pub async fn begin_transaction(&self) -> Result<DatabaseTransaction, AppError> {
        self.repository.db().begin().await.map_err(AppError::from)
    }

    pub async fn get_table_with_fields_in_transaction(
        &self,
        uuid: Uuid,
        transaction: &DatabaseTransaction,
    ) -> Result<CustomTableResponse, AppError> {
        let table = self.repository.find_table_by_uuid_in_tx(transaction, uuid).await?
            .ok_or(AppError::Validation(format!("table {} not found", uuid)))?;
        let fields = self.repository.list_fields_by_table_uuid_in_tx(transaction, uuid).await?;
        Ok(CustomTableResponse {
            uuid: table.uuid,
            plural_name: table.plural_name,
            singular_name: table.singular_name,
            normalized_name: table.normalized_name,
            slug: table.slug,
            symbol: table.symbol,
            relation_display_fields: table.relation_display_fields,
            relation_filter_fields: table.relation_filter_fields,
            custom_fields: Some(fields.into_iter().map(CustomFieldResponse::from).collect()),
            created_at: table.created_at,
            updated_at: table.updated_at,
        })
    }

    pub async fn create_table_in_transaction(
        &self,
        payload: CreateCustomTableRequest,
        transaction: &DatabaseTransaction,
    ) -> Result<CustomTableResponse, AppError> {
        let plural_name = payload.plural_name.trim();
        let singular_name = payload.singular_name.trim();
        if plural_name.is_empty() || singular_name.is_empty() {
            return Err(AppError::Validation("plural_name and singular_name are required".to_string()));
        }

        let normalized_name = normalize_name(plural_name);
        let slug = slugify(&normalized_name);
        if self.table_exists_by_slug_or_normalized_name(Some(transaction), &slug, &normalized_name).await? {
            return Err(AppError::Validation(format!(
                "a table with normalized_name '{}' or slug '{}' already exists",
                normalized_name, slug
            )));
        }

        let table = self.repository.create_table(
            Some(transaction),
            plural_name.to_string(),
            singular_name.to_string(),
            payload.symbol.trim().to_string(),
            normalized_name,
            slug,
        ).await?;

        self.create_physical_table_for_custom_table_in_tx(&table, transaction).await?;
        self.create_field_in_transaction(
            table.uuid,
            CreateCustomFieldRequest {
                name: "id".to_string(),
                normalized_name: None,
                field_type: FieldType::Id,
                is_unique: Some(true),
                is_required: Some(true),
                props: None,
            },
            transaction,
        ).await?;

        Ok(table.into())
    }

    pub async fn create_field_in_transaction(
        &self,
        table_uuid: Uuid,
        payload: CreateCustomFieldRequest,
        transaction: &DatabaseTransaction,
    ) -> Result<CustomFieldResponse, AppError> {
        self.repository.find_table_by_uuid_in_tx(transaction, table_uuid).await?
            .ok_or(AppError::Validation(format!("table {} not found", table_uuid)))?;

        let name = payload.name.trim();
        if name.is_empty() {
            return Err(AppError::Validation("field name is required".to_string()));
        }
        let field_type_name = payload.field_type.as_str();
        let props = payload.props.clone().unwrap_or(serde_json::json!({}));
        FieldTypeRegistry::run_hook(field_type_name, FieldLifecycleEvent::BeforeCreate, None, &props)
            .map_err(|err| AppError::Validation(err.to_string()))?;

        let normalized_name = payload.normalized_name.unwrap_or_else(|| normalize_name(name));
        if payload.field_type == FieldType::Id && normalized_name != "id" {
            return Err(AppError::Validation("the id field type is reserved for the id column".to_string()));
        }
        if self.field_exists_by_normalized_name(Some(transaction), table_uuid, &normalized_name).await? {
            return Err(AppError::Validation(format!(
                "a field with normalized_name '{}' already exists in table {}",
                normalized_name, table_uuid
            )));
        }

        let field = self.repository.create_field(
            Some(transaction),
            table_uuid,
            name.to_string(),
            normalized_name,
            field_type_name.to_string(),
            payload.is_unique.unwrap_or(false),
            payload.is_required.unwrap_or(false),
            props,
        ).await?;

        self.add_physical_column_to_custom_table_in_tx(transaction, table_uuid, &field).await?;
        let response = CustomFieldResponse::from(field);
        payload.field_type.after_create(&response.props)
            .map_err(|err| AppError::Validation(err.to_string()))?;
        Ok(response)
    }

    pub async fn update_field_props_in_transaction(
        &self,
        field_uuid: Uuid,
        props: serde_json::Value,
        transaction: &DatabaseTransaction,
    ) -> Result<CustomFieldResponse, AppError> {
        let field = self.repository.find_field_by_uuid_in_tx(transaction, field_uuid).await?
            .ok_or(AppError::Validation(format!("field {} not found", field_uuid)))?;
        let old_props = field.props.clone();
        let field_type = FieldType::from_str(&field.r#type)
            .map_err(|err| AppError::Validation(err.to_string()))?;
        FieldTypeRegistry::run_hook(
            field_type.as_str(),
            FieldLifecycleEvent::BeforeUpdate,
            Some(&old_props),
            &props,
        ).map_err(|err| AppError::Validation(err.to_string()))?;
        let updated = self.repository.update_field(
            Some(transaction), field, None, None, None, None, None, Some(props),
        ).await?;
        let response = CustomFieldResponse::from(updated);
        field_type.after_update(&old_props, &response.props)
            .map_err(|err| AppError::Validation(err.to_string()))?;
        Ok(response)
    }

    pub async fn update_relation_metadata_in_transaction(
        &self,
        uuid: Uuid,
        payload: UpdateCustomTableRelationMetadataRequest,
        transaction: &DatabaseTransaction,
    ) -> Result<CustomTableResponse, AppError> {
        let model = self.repository.find_table_by_uuid_in_tx(transaction, uuid).await?
            .ok_or(AppError::Validation(format!("table {} not found", uuid)))?;
        let fields = self.repository.list_fields_by_table_uuid_in_tx(transaction, uuid).await?;
        let field_uuids = fields.into_iter().map(|field| field.uuid).collect::<HashSet<_>>();
        let display_fields = payload.relation_display_fields;
        let filter_fields = payload.relation_filter_fields;
        for field_uuid in display_fields.iter().flatten().flatten().chain(filter_fields.iter().flatten()) {
            if !field_uuids.contains(field_uuid) {
                return Err(AppError::Validation(format!("field {} does not belong to custom table {}", field_uuid, uuid)));
            }
        }
        let relation_display_fields = display_fields.map(serde_json::to_value).transpose()
            .map_err(|error| AppError::Validation(error.to_string()))?;
        let relation_filter_fields = filter_fields.map(serde_json::to_value).transpose()
            .map_err(|error| AppError::Validation(error.to_string()))?;
        self.repository.update_relation_metadata(
            Some(transaction), model, relation_display_fields, relation_filter_fields,
        ).await.map(Into::into).map_err(AppError::from)
    }

    pub async fn update_table(
        &self,
        uuid: uuid::Uuid,
        payload: UpdateCustomTableRequest,
    ) -> Result<CustomTableResponse, AppError> {
        self.update_table_with_transaction(uuid, payload, None).await
    }

    pub async fn update_table_with_transaction(
        &self,
        uuid: uuid::Uuid,
        payload: UpdateCustomTableRequest,
        transaction: Option<&DatabaseTransaction>,
    ) -> Result<CustomTableResponse, AppError> {
        if let Some(transaction) = transaction {
            return self
                .update_table_in_transaction(uuid, payload, transaction)
                .await;
        }

        // Keep the physical table rename and metadata update atomic, even when
        // this method is called without an existing transaction.
        let transaction = self.repository.db().begin().await.map_err(AppError::from)?;
        let result = self
            .update_table_in_transaction(uuid, payload, &transaction)
            .await?;
        transaction.commit().await.map_err(AppError::from)?;

        Ok(result)
    }

    async fn update_table_in_transaction(
        &self,
        uuid: Uuid,
        payload: UpdateCustomTableRequest,
        transaction: &DatabaseTransaction,
    ) -> Result<CustomTableResponse, AppError> {
        let model = self
            .repository
            .find_table_by_uuid_in_tx(transaction, uuid)
            .await?
            .ok_or(AppError::Validation(format!("table {} not found", uuid)))?;

        let plural_name = payload.plural_name.map(|v| v.trim().to_string());
        let singular_name = payload.singular_name.map(|v| v.trim().to_string());
        let symbol = payload.symbol.map(|v| v.trim().to_string());

        let normalized_name = plural_name
            .clone()
            .map(|value| normalize_name(&value))
            .unwrap_or_else(|| model.normalized_name.clone());
        let new_slug = slugify(&normalized_name);

        // The physical PostgreSQL table is named from the slug. Rename it
        // before updating metadata so both changes remain consistent.
        if new_slug != model.slug {
            let old_table_name =
                sanitize_sql_identifier(&format!("custom_table_{}", model.slug));
            let new_table_name =
                sanitize_sql_identifier(&format!("custom_table_{}", new_slug));

            transaction
                .execute(Statement::from_string(
                    DatabaseBackend::Postgres,
                    format!("ALTER TABLE {old_table_name} RENAME TO {new_table_name};"),
                ))
                .await
                .map_err(AppError::from)?;
        }

        let table = self
            .repository
            .update_table(
                Some(transaction),
                model,
                plural_name,
                singular_name,
                symbol,
                Some(normalized_name),
                Some(new_slug),
            )
            .await?;

        Ok(table.into())
    }

    pub async fn update_relation_metadata(
        &self,
        uuid: uuid::Uuid,
        payload: UpdateCustomTableRelationMetadataRequest,
    ) -> Result<CustomTableResponse, AppError> {
        let model = self
            .repository
            .find_table_by_uuid(uuid)
            .await?
            .ok_or(AppError::Validation(format!("table {} not found", uuid)))?;

        let field_uuids = self
            .repository
            .list_fields_by_table_uuid(uuid)
            .await?
            .into_iter()
            .map(|field| field.uuid)
            .collect::<std::collections::HashSet<_>>();

        let display_fields = payload.relation_display_fields;
        let filter_fields = payload.relation_filter_fields;

        for field_uuid in display_fields.iter().flatten().flatten().chain(
            filter_fields.iter().flatten(),
        ) {
            if !field_uuids.contains(field_uuid) {
                return Err(AppError::Validation(format!(
                    "field {} does not belong to custom table {}",
                    field_uuid, uuid
                )));
            }
        }

        let relation_display_fields = display_fields
            .map(serde_json::to_value)
            .transpose()
            .map_err(|error| AppError::Validation(error.to_string()))?;
        let relation_filter_fields = filter_fields
            .map(serde_json::to_value)
            .transpose()
            .map_err(|error| AppError::Validation(error.to_string()))?;

        self.repository
            .update_relation_metadata(
                None,
                model,
                relation_display_fields,
                relation_filter_fields,
            )
            .await
            .map(Into::into)
            .map_err(AppError::from)
    }

    pub async fn delete_table(&self, uuid: uuid::Uuid) -> Result<(), AppError> {
        let table = self
            .repository
            .find_table_by_uuid(uuid)
            .await?
            .ok_or(AppError::Validation(format!("table {} not found", uuid)))?;

        let table_name = format!("custom_table_{}", table.slug);
        let safe_table_name = sanitize_sql_identifier(&table_name);

        self.repository.delete_table(uuid).await?;

        self.repository
            .db()
            .execute(Statement::from_string(
                DatabaseBackend::Postgres,
                format!("DROP TABLE IF EXISTS {safe_table_name};"),
            ))
            .await
            .map_err(AppError::from)?;

        Ok(())
    }

    pub async fn list_fields_by_table_uuid(
        &self,
        table_uuid: uuid::Uuid,
    ) -> Result<Vec<CustomFieldResponse>, AppError> {
        let fields = self
            .repository
            .list_fields_by_table_uuid(table_uuid)
            .await?;

        Ok(fields.into_iter().map(CustomFieldResponse::from).collect())
    }

    pub async fn create_field(
        &self,
        table_uuid: uuid::Uuid,
        payload: CreateCustomFieldRequest,
    ) -> Result<CustomFieldResponse, AppError> {
        self.repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or(AppError::Validation(format!(
                "table {} not found",
                table_uuid
            )))?;

        let name = payload.name.trim();
        if name.is_empty() {
            return Err(AppError::Validation("field name is required".to_string()));
        }

        let field_type_name = payload.field_type.as_str();
        let props = payload.props.clone().unwrap_or(serde_json::json!({}));
        FieldTypeRegistry::run_hook(
            field_type_name,
            FieldLifecycleEvent::BeforeCreate,
            None,
            &props,
        )
        .map_err(|err| AppError::Validation(err.to_string()))?;
        if payload.field_type == FieldType::RelationMultiple {
            self.validate_relation_multiple_layout_props(&props).await?;
        }

        let normalized_name = payload
            .normalized_name
            .unwrap_or_else(|| normalize_name(name));
        if payload.field_type == FieldType::Id && normalized_name != "id" {
            return Err(AppError::Validation(
                "the id field type is reserved for the id column".to_string(),
            ));
        }
        if self.field_exists_by_normalized_name(None, table_uuid, &normalized_name).await? {
            return Err(AppError::Validation(format!(
                "a field with normalized_name '{}' already exists in table {}",
                normalized_name, table_uuid
            )));
        }

        if payload.is_required.unwrap_or(false) {
            self.ensure_required_field_is_safe_for_table(table_uuid, &normalized_name)
                .await?;
        }

        let transaction = self.repository.db().begin().await?;

        let field = self
            .repository
            .create_field(
                Some(&transaction),
                table_uuid,
                name.to_string(),
                normalized_name,
                field_type_name.to_string(),
                payload.is_unique.unwrap_or(false),
                payload.is_required.unwrap_or(false),
                props,
            )
            .await?;

        self.add_physical_column_to_custom_table_in_tx(&transaction, table_uuid, &field)
            .await?;

        transaction.commit().await?;

        let field_response = CustomFieldResponse::from(field.clone());
        let field_type = FieldType::from_str(field_type_name)
            .map_err(|err| AppError::Validation(err.to_string()))?;
        field_type
            .after_create(&field_response.props)
            .map_err(|err| AppError::Validation(err.to_string()))?;

        Ok(field_response)
    }

    async fn validate_relation_multiple_layout_props(
        &self,
        props: &serde_json::Value,
    ) -> Result<(), AppError> {
        let Some(field_uuids) = configured_line_management_field_uuids(props)
            .map_err(|err| AppError::Validation(err.to_string()))?
        else {
            return Ok(());
        };
        if field_uuids.is_empty() {
            return Ok(());
        }

        let table_uuid = props
            .get("table_uuid")
            .and_then(serde_json::Value::as_str)
            .and_then(|value| Uuid::parse_str(value).ok())
            .ok_or_else(|| {
                AppError::Validation(
                    "relation_multiple table_uuid must be a valid UUID".to_string(),
                )
            })?;
        self.repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or(AppError::Validation(format!(
                "related table {} not found",
                table_uuid
            )))?;

        let related_fields = self
            .repository
            .list_fields_by_table_uuid(table_uuid)
            .await?
            .into_iter()
            .map(|field| field.uuid)
            .collect::<HashSet<_>>();
        if let Some(field_uuid) = field_uuids
            .into_iter()
            .find(|field_uuid| !related_fields.contains(field_uuid))
        {
            return Err(AppError::Validation(format!(
                "line_management field {} does not belong to related table {}",
                field_uuid, table_uuid
            )));
        }

        Ok(())
    }

    async fn validate_relation_multiple_layout_props_with_transaction(
        &self,
        props: &serde_json::Value,
        transaction: Option<&DatabaseTransaction>,
    ) -> Result<(), AppError> {
        let Some(field_uuids) = configured_line_management_field_uuids(props)
            .map_err(|err| AppError::Validation(err.to_string()))?
        else {
            return Ok(());
        };
        if field_uuids.is_empty() {
            return Ok(());
        }

        let table_uuid = props.get("table_uuid")
            .and_then(serde_json::Value::as_str)
            .and_then(|value| Uuid::parse_str(value).ok())
            .ok_or_else(|| AppError::Validation(
                "relation_multiple table_uuid must be a valid UUID".to_string()
            ))?;

        let related_table = match transaction {
            Some(tx) => self.repository.find_table_by_uuid_in_tx(tx, table_uuid).await?,
            None => self.repository.find_table_by_uuid(table_uuid).await?,
        };
        related_table.ok_or(AppError::Validation(format!(
            "related table {} not found", table_uuid
        )))?;

        let related_fields = match transaction {
            Some(tx) => self.repository.list_fields_by_table_uuid_in_tx(tx, table_uuid).await?,
            None => self.repository.list_fields_by_table_uuid(table_uuid).await?,
        }.into_iter().map(|field| field.uuid).collect::<HashSet<_>>();

        if let Some(field_uuid) = field_uuids.into_iter().find(|uuid| !related_fields.contains(uuid)) {
            return Err(AppError::Validation(format!(
                "line_management field {} does not belong to related table {}",
                field_uuid, table_uuid
            )));
        }
        Ok(())
    }

    pub async fn update_field(
        &self,
        field_uuid: uuid::Uuid,
        name: Option<String>,
        field_type: Option<FieldType>,
        is_unique: Option<bool>,
        is_required: Option<bool>,
        props: Option<serde_json::Value>,
    ) -> Result<CustomFieldResponse, AppError> {
        self.update_field_with_transaction(
            field_uuid, name, field_type, is_unique, is_required, props, None,
        ).await
    }

    pub async fn update_field_with_transaction(
        &self,
        field_uuid: uuid::Uuid,
        name: Option<String>,
        field_type: Option<FieldType>,
        is_unique: Option<bool>,
        is_required: Option<bool>,
        props: Option<serde_json::Value>,
        transaction: Option<&DatabaseTransaction>,
    ) -> Result<CustomFieldResponse, AppError> {
        let field = match transaction {
            Some(tx) => self.repository.find_field_by_uuid_in_tx(tx, field_uuid).await?,
            None => self.repository.find_field_by_uuid(field_uuid).await?,
        }
            .ok_or(AppError::Validation(format!(
                "field {} not found",
                field_uuid
            )))?;

        let current_type = FieldType::from_str(&field.r#type)
            .map_err(|err| AppError::Validation(err.to_string()))?;
        if (current_type == FieldType::Id || field_type == Some(FieldType::Id))
            && field_type.is_some_and(|next_type| next_type != current_type)
        {
            return Err(AppError::Validation(
                "the id field type cannot be changed after creation".to_string(),
            ));
        }
        if (current_type == FieldType::RelationMultiple
            || field_type == Some(FieldType::RelationMultiple))
            && field_type.is_some_and(|next_type| next_type != current_type)
        {
            return Err(AppError::Validation(
                "relation_multiple fields cannot be converted to or from another field type"
                    .to_string(),
            ));
        }

        let old_props = field.props.clone();
        let next_props = props.clone().unwrap_or_else(|| field.props.clone());

        let next_type = field_type.unwrap_or(current_type);
        if field_type.is_some() || props.is_some() {
            FieldTypeRegistry::run_hook(
                next_type.as_str(),
                FieldLifecycleEvent::BeforeUpdate,
                Some(&old_props),
                &next_props,
            )
            .map_err(|err| AppError::Validation(err.to_string()))?;
            if next_type == FieldType::RelationMultiple {
                self.validate_relation_multiple_layout_props_with_transaction(&next_props, transaction)
                    .await?;
            }
        }

        let next_name = name.map(|n| n.trim().to_string());
        let next_normalized = next_name
            .clone()
            .map(|n| normalize_name(&n))
            .or(Some(field.normalized_name.clone()));
        if field.normalized_name == "id" && next_normalized.as_deref() != Some("id") {
            return Err(AppError::Validation(
                "the id field name cannot be changed".to_string(),
            ));
        }

        let previous_field = field.clone();
        let target_required = is_required.unwrap_or(field.is_required);

        if field_type.is_some() || props.is_some() {
            let mut next_fields = self
                .repository
                .list_fields_by_table_uuid(field.table_uuid)
                .await?;
            let next_field = next_fields
                .iter_mut()
                .find(|candidate| candidate.uuid == field_uuid)
                .ok_or_else(|| {
                    AppError::Validation(format!("field {} not found", field_uuid))
                })?;
            if let Some(next_type) = field_type {
                next_field.r#type = next_type.as_str().to_string();
            }
            if let Some(next_props) = &props {
                next_field.props = next_props.clone();
            }

            let views = match transaction {
                Some(tx) => custom_table_views::Entity::find()
                    .filter(custom_table_views::Column::TableUuid.eq(field.table_uuid))
                    .all(tx)
                    .await,
                None => custom_table_views::Entity::find()
                    .filter(custom_table_views::Column::TableUuid.eq(field.table_uuid))
                    .all(self.repository.db())
                    .await,
            }.map_err(AppError::from)?;
            for view in views {
                validate_layout(&view.layout, &next_fields).map_err(|error| {
                    AppError::Validation(format!(
                        "field update would invalidate saved view '{}': {}",
                        view.name, error
                    ))
                })?;
            }
        }

        if target_required && !field.is_required {
            self.ensure_required_field_is_safe_for_table_with_transaction(
                field.table_uuid,
                &next_normalized
                    .clone()
                    .unwrap_or_else(|| field.normalized_name.clone()),
                transaction,
            )
            .await?;
        }

        let owned_transaction = if transaction.is_none() {
            Some(self.repository.db().begin().await?)
        } else {
            None
        };
        let active_transaction = transaction.or(owned_transaction.as_ref())
            .expect("an owned transaction is created when no transaction is supplied");

        let updated = self.repository.update_field(
            Some(active_transaction),
            field,
            next_name,
            next_normalized,
            field_type.map(|t| t.as_str().to_string()),
            is_unique,
            is_required,
            props,
        ).await?;

        let response = CustomFieldResponse::from(updated.clone());
        if let Some(field_type) = &field_type {
            field_type
                .after_update(&old_props, &response.props)
                .map_err(|err| AppError::Validation(err.to_string()))?;
        }

        self.sync_physical_field_update_in_tx(active_transaction, field_uuid, &response, &previous_field)
            .await?;

        if let Some(owned) = owned_transaction {
            owned.commit().await?;
        }

        Ok(response)
    }

    pub async fn delete_field(&self, field_uuid: uuid::Uuid) -> Result<(), AppError> {
        let field = self
            .repository
            .find_field_by_uuid(field_uuid)
            .await?
            .ok_or(AppError::Validation(format!(
                "field {} not found",
                field_uuid
            )))?;

        if field.normalized_name == "id" {
            return Err(AppError::Validation(
                "the id field cannot be deleted".to_string(),
            ));
        }

        let views = custom_table_views::Entity::find()
            .filter(custom_table_views::Column::TableUuid.eq(field.table_uuid))
            .all(self.repository.db())
            .await
            .map_err(AppError::from)?;
        if views
            .iter()
            .any(|view| layout_references_field(&view.layout, field_uuid))
        {
            return Err(AppError::Validation(
                "field is referenced by a saved view; update or delete that view first".to_string(),
            ));
        }

        let props = field.props.clone();
        let field_type = FieldType::from_str(field.r#type.as_str())
            .map_err(|err| AppError::Validation(err.to_string()))?;

        field_type
            .before_delete(&props)
            .map_err(|err| AppError::Validation(err.to_string()))?;

        let table = self
            .repository
            .find_table_by_uuid(field.table_uuid)
            .await?
            .ok_or(AppError::Validation(format!(
                "table {} not found",
                field.table_uuid
            )))?;

        let table_name = format!("custom_table_{}", table.slug);
        let safe_table_name = sanitize_sql_identifier(&table_name);
        let safe_column_name = sanitize_sql_identifier(&field.normalized_name);

        let transaction = self.repository.db().begin().await?;
        if let Some(cleanup_sql) = field_type.cleanup_field_data_sql(field_uuid) {
            transaction
                .execute(Statement::from_string(
                    DatabaseBackend::Postgres,
                    cleanup_sql,
                ))
                .await
                .map_err(AppError::from)?;

        }
        self.repository
            .delete_field(&transaction, field_uuid)
            .await
            .map_err(AppError::from)?;
        transaction
            .execute(Statement::from_string(
                DatabaseBackend::Postgres,
                format!("ALTER TABLE {safe_table_name} DROP COLUMN IF EXISTS {safe_column_name};"),
            ))
            .await
            .map_err(AppError::from)?;
        transaction.commit().await.map_err(AppError::from)?;

        field_type
            .after_delete(&props)
            .map_err(|err| AppError::Validation(err.to_string()))?;

        Ok(())
    }

    async fn sync_physical_field_update(
        &self,
        field_uuid: uuid::Uuid,
        response: &CustomFieldResponse,
        previous: &crate::entities::custom_table_fields::Model,
    ) -> Result<(), AppError> {
        let table = self.repository
            .find_table_by_uuid(previous.table_uuid)
            .await?
            .ok_or(AppError::Validation(format!("table {} not found", previous.table_uuid)))?;

        let safe_table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));
        let previous_name = sanitize_sql_identifier(&previous.normalized_name);
        let next_name = sanitize_sql_identifier(&response.normalized_name);

        if previous.normalized_name != response.normalized_name {
            self.repository
                .db()
                .execute(Statement::from_string(
                    DatabaseBackend::Postgres,
                    format!(
                        "ALTER TABLE {safe_table_name} RENAME COLUMN {previous_name} TO {next_name};"
                    ),
                ))
                .await
                .map_err(AppError::from)?;
        }

        let next_type = FieldType::from_str(&response.field_type)
            .map_err(|err| AppError::Validation(err.to_string()))?;
        let should_be_required = response.is_required && next_type != FieldType::File;
        let was_required = previous.is_required
            && FieldType::from_str(&previous.r#type)
                .map_err(|err| AppError::Validation(err.to_string()))? != FieldType::File;

        if was_required != should_be_required {
            if should_be_required {
                self.repository
                    .db()
                    .execute(Statement::from_string(
                        DatabaseBackend::Postgres,
                        format!(
                            "ALTER TABLE {safe_table_name} ALTER COLUMN {next_name} SET NOT NULL;"
                        ),
                    ))
                    .await
                    .map_err(AppError::from)?;
            } else {
                self.repository
                    .db()
                    .execute(Statement::from_string(
                        DatabaseBackend::Postgres,
                        format!(
                            "ALTER TABLE {safe_table_name} ALTER COLUMN {next_name} DROP NOT NULL;"
                        ),
                    ))
                    .await
                    .map_err(AppError::from)?;
            }
        }

        if previous.is_unique != response.is_unique {
            let index_name = format!(
                "idx_{}_{}_unique",
                sanitize_sql_identifier(&table.slug),
                sanitize_sql_identifier(&response.normalized_name)
            );

            if response.is_unique {
                self.repository
                    .db()
                    .execute(Statement::from_string(
                        DatabaseBackend::Postgres,
                        format!(
                            "CREATE UNIQUE INDEX IF NOT EXISTS {index_name} ON {safe_table_name} ({next_name});"
                        ),
                    ))
                    .await
                    .map_err(AppError::from)?;
            } else {
                self.repository
                    .db()
                    .execute(Statement::from_string(
                        DatabaseBackend::Postgres,
                        format!("DROP INDEX IF EXISTS {index_name};"),
                    ))
                    .await
                    .map_err(AppError::from)?;
            }
        }

        let previous_type = FieldType::from_str(&previous.r#type)
            .map_err(|err| AppError::Validation(err.to_string()))?;
        let next_type = FieldType::from_str(&response.field_type)
            .map_err(|err| AppError::Validation(err.to_string()))?;

        if previous_type != next_type || previous.props != response.props {
            let next_sql_type = next_type
                .postgres_sql_type(&response.props)
                .map_err(|err| AppError::Validation(err.to_string()))?;

            self.repository
                .db()
                .execute(Statement::from_string(
                    DatabaseBackend::Postgres,
                    format!(
                        "ALTER TABLE {safe_table_name} ALTER COLUMN {next_name} TYPE {next_sql_type};"
                    ),
                ))
                .await
                .map_err(AppError::from)?;

            let default_sql = match next_type
                .postgres_sql_default(&response.props)
                .map_err(|err| AppError::Validation(err.to_string()))?
            {
                Some(default) => format!(
                    "ALTER TABLE {safe_table_name} ALTER COLUMN {next_name} SET DEFAULT {default};"
                ),
                None => format!(
                    "ALTER TABLE {safe_table_name} ALTER COLUMN {next_name} DROP DEFAULT;"
                ),
            };
            self.repository
                .db()
                .execute(Statement::from_string(
                    DatabaseBackend::Postgres,
                    default_sql,
                ))
                .await
                .map_err(AppError::from)?;
        }

        let _ = field_uuid;
        Ok(())
    }

    async fn create_physical_table_for_custom_table_in_tx(
        &self,
        table: &crate::entities::custom_tables::Model,
        transaction: &DatabaseTransaction,
    ) -> Result<(), AppError> {
        let safe_table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));
        transaction.execute(Statement::from_string(
            DatabaseBackend::Postgres,
            format!("CREATE TABLE IF NOT EXISTS {safe_table_name} ();"),
        )).await.map_err(AppError::from)?;
        Ok(())
    }

    async fn create_physical_table_for_custom_table(
        &self,
        table: &crate::entities::custom_tables::Model,
    ) -> Result<(), AppError> {
        let table_name = format!("custom_table_{}", table.slug);
        let safe_table_name = sanitize_sql_identifier(&table_name);

        let create_table_sql = format!("CREATE TABLE IF NOT EXISTS {safe_table_name} ();");

        self.repository
            .db()
            .execute(Statement::from_string(
                DatabaseBackend::Postgres,
                create_table_sql,
            ))
            .await
            .map_err(AppError::from)?;

        Ok(())
    }

    async fn add_physical_column_to_custom_table(
        &self,
        table_uuid: uuid::Uuid,
        field: &crate::entities::custom_table_fields::Model,
    ) -> Result<(), AppError> {
        let table = self
            .repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or(AppError::Validation(format!(
                "table {} not found",
                table_uuid
            )))?;

        let field_type = FieldType::from_str(&field.r#type)
            .map_err(|err| AppError::Validation(err.to_string()))?;
        let safe_column_name = sanitize_sql_identifier(&field.normalized_name);
        let sql_type = field_type
            .postgres_sql_type(&field.props)
            .map_err(|err| AppError::Validation(err.to_string()))?;
        let default_clause = field_type
            .postgres_sql_default(&field.props)
            .map_err(|err| AppError::Validation(err.to_string()))?
            .map(|default| format!(" DEFAULT {default}"))
            .unwrap_or_default();
        // File fields must remain nullable so a user can remove an attachment,
        // even when the field metadata is marked as required.
        let nullability = if field.is_required && field_type != FieldType::File {
            "NOT NULL"
        } else {
            "NULL"
        };
        let unique_clause = if field.is_unique { " UNIQUE" } else { "" };
        let identity_clause = if field_type == FieldType::Id {
            " GENERATED BY DEFAULT AS IDENTITY"
        } else {
            ""
        };

        let alter_sql = format!(
            "ALTER TABLE custom_table_{} ADD COLUMN IF NOT EXISTS {safe_column_name} {sql_type}{default_clause}{identity_clause} {nullability}{unique_clause};",
            table.slug
        );

        self.repository
            .db()
            .execute(Statement::from_string(DatabaseBackend::Postgres, alter_sql))
            .await
            .map_err(AppError::from)?;

        Ok(())
    }

    async fn ensure_required_field_is_safe_for_table(
        &self,
        table_uuid: uuid::Uuid,
        field_name: &str,
    ) -> Result<(), AppError> {
        self.ensure_required_field_is_safe_for_table_with_transaction(table_uuid, field_name, None).await
    }

    async fn ensure_required_field_is_safe_for_table_with_transaction(
        &self,
        table_uuid: uuid::Uuid,
        field_name: &str,
        transaction: Option<&DatabaseTransaction>,
    ) -> Result<(), AppError> {
        let normalized = normalize_name(field_name);
        if normalized == "id" {
            return Ok(());
        }

        let table = match transaction {
            Some(tx) => self.repository.find_table_by_uuid_in_tx(tx, table_uuid).await?,
            None => self.repository.find_table_by_uuid(table_uuid).await?,
        }.ok_or(AppError::Validation(format!("table {} not found", table_uuid)))?;

        let table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));
        let column_name = sanitize_sql_identifier(field_name);

        let exists_sql = format!(
            "SELECT 1 FROM information_schema.columns WHERE table_schema = current_schema() AND table_name = '{table_name}' AND column_name = '{column_name}' LIMIT 1;"
        );
        let exists = match transaction {
            Some(tx) => tx.query_one(Statement::from_string(DatabaseBackend::Postgres, exists_sql)).await,
            None => self.repository.db().query_one(Statement::from_string(DatabaseBackend::Postgres, exists_sql)).await,
        }.map_err(AppError::from)?;

        if exists.is_none() {
            return Ok(());
        }

        let count_sql = format!(
            "SELECT COUNT(*) AS count FROM {table_name} WHERE {column_name} IS NULL OR {column_name} = ''",
        );

        let row = match transaction {
            Some(tx) => tx.query_one(Statement::from_string(DatabaseBackend::Postgres, count_sql)).await,
            None => self.repository.db().query_one(Statement::from_string(DatabaseBackend::Postgres, count_sql)).await,
        }.map_err(AppError::from)?
            .ok_or_else(|| AppError::Validation("unable to validate table rows".to_string()))?;

        let count: i64 = row.try_get("", "count").map_err(AppError::from)?;
        if count > 0 {
            return Err(AppError::Validation(format!(
                "cannot set required field '{}' because the table contains existing rows with missing values",
                field_name
            )));
        }

        Ok(())
    }

    async fn add_physical_column_to_custom_table_in_tx(
        &self,
        transaction: &sea_orm::DatabaseTransaction,
        table_uuid: uuid::Uuid,
        field: &crate::entities::custom_table_fields::Model,
    ) -> Result<(), AppError> {
        let table = self
            .repository
            .find_table_by_uuid_in_tx(transaction, table_uuid)
            .await?
            .ok_or(AppError::Validation(format!(
                "table {} not found",
                table_uuid
            )))?;

        let field_type = FieldType::from_str(&field.r#type)
            .map_err(|err| AppError::Validation(err.to_string()))?;

        let safe_column_name = sanitize_sql_identifier(&field.normalized_name);

        let sql_type = field_type
            .postgres_sql_type(&field.props)
            .map_err(|err| AppError::Validation(err.to_string()))?;
        let default_clause = field_type
            .postgres_sql_default(&field.props)
            .map_err(|err| AppError::Validation(err.to_string()))?
            .map(|default| format!(" DEFAULT {default}"))
            .unwrap_or_default();

        let nullability = if field.is_required {
            "NOT NULL"
        } else {
            "NULL"
        };

        let unique_clause = if field.is_unique { " UNIQUE" } else { "" };
        let identity_clause = if field_type == FieldType::Id {
            " GENERATED BY DEFAULT AS IDENTITY"
        } else {
            ""
        };

        let alter_sql = format!(
            "ALTER TABLE custom_table_{} ADD COLUMN {safe_column_name} {sql_type}{default_clause}{identity_clause} {nullability}{unique_clause};",
            table.slug
        );

        transaction
            .execute(Statement::from_string(DatabaseBackend::Postgres, alter_sql))
            .await
            .map_err(|err| {
                let is_duplicate_column = match &err {
                    DbErr::Exec(RuntimeErr::SqlxError(error))
                    | DbErr::Query(RuntimeErr::SqlxError(error)) => match error.deref() {
                        SqlxError::Database(db_err) => db_err.code().as_deref() == Some("42701"),
                        _ => false,
                    },
                    _ => false,
                };

                if is_duplicate_column {
                    AppError::Validation(format!(
                        "La colonne '{}' existe déjà dans la table '{}'.",
                        field.normalized_name, table.slug
                    ))
                } else {
                    AppError::from(err)
                }
            })?;

        Ok(())
    }

    async fn sync_physical_field_update_in_tx(
        &self,
        transaction: &sea_orm::DatabaseTransaction,
        field_uuid: uuid::Uuid,
        response: &CustomFieldResponse,
        previous: &crate::entities::custom_table_fields::Model,
    ) -> Result<(), AppError> {
        let table = self.repository
            .find_table_by_uuid_in_tx(transaction, previous.table_uuid)
            .await?
            .ok_or(AppError::Validation(format!(
                "table {} not found",
                previous.table_uuid
            )))?;

        let safe_table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));
        let previous_name = sanitize_sql_identifier(&previous.normalized_name);
        let next_name = sanitize_sql_identifier(&response.normalized_name);

        if previous.normalized_name != response.normalized_name {
            transaction
                .execute(Statement::from_string(
                    DatabaseBackend::Postgres,
                    format!(
                        "ALTER TABLE {safe_table_name} RENAME COLUMN {previous_name} TO {next_name};"
                    ),
                ))
                .await
                .map_err(AppError::from)?;
        }

        if previous.is_required != response.is_required {
            if response.is_required {
                transaction
                    .execute(Statement::from_string(
                        DatabaseBackend::Postgres,
                        format!(
                            "ALTER TABLE {safe_table_name} ALTER COLUMN {next_name} SET NOT NULL;"
                        ),
                    ))
                    .await
                    .map_err(AppError::from)?;
            } else {
                transaction
                    .execute(Statement::from_string(
                        DatabaseBackend::Postgres,
                        format!(
                            "ALTER TABLE {safe_table_name} ALTER COLUMN {next_name} DROP NOT NULL;"
                        ),
                    ))
                    .await
                    .map_err(AppError::from)?;
            }
        }

        if previous.is_unique != response.is_unique {
            let index_name = format!(
                "idx_{}_{}_unique",
                sanitize_sql_identifier(&table.slug),
                sanitize_sql_identifier(&response.normalized_name)
            );

            if response.is_unique {
                transaction
                    .execute(Statement::from_string(
                        DatabaseBackend::Postgres,
                        format!(
                            "CREATE UNIQUE INDEX IF NOT EXISTS {index_name} ON {safe_table_name} ({next_name});"
                        ),
                    ))
                    .await
                    .map_err(AppError::from)?;
            } else {
                transaction
                    .execute(Statement::from_string(
                        DatabaseBackend::Postgres,
                        format!("DROP INDEX IF EXISTS {index_name};"),
                    ))
                    .await
                    .map_err(AppError::from)?;
            }
        }

        let previous_type = FieldType::from_str(&previous.r#type)
            .map_err(|err| AppError::Validation(err.to_string()))?;
        let next_type = FieldType::from_str(&response.field_type)
            .map_err(|err| AppError::Validation(err.to_string()))?;

        if previous_type != next_type || previous.props != response.props {
            let next_sql_type = next_type
                .postgres_sql_type(&response.props)
                .map_err(|err| AppError::Validation(err.to_string()))?;

            transaction
                .execute(Statement::from_string(
                    DatabaseBackend::Postgres,
                    format!(
                        "ALTER TABLE {safe_table_name} ALTER COLUMN {next_name} TYPE {next_sql_type};"
                    ),
                ))
                .await
                .map_err(AppError::from)?;

            let default_sql = match next_type
                .postgres_sql_default(&response.props)
                .map_err(|err| AppError::Validation(err.to_string()))?
            {
                Some(default) => format!(
                    "ALTER TABLE {safe_table_name} ALTER COLUMN {next_name} SET DEFAULT {default};"
                ),
                None => format!(
                    "ALTER TABLE {safe_table_name} ALTER COLUMN {next_name} DROP DEFAULT;"
                ),
            };
            transaction
                .execute(Statement::from_string(
                    DatabaseBackend::Postgres,
                    default_sql,
                ))
                .await
                .map_err(AppError::from)?;
        }

        let _ = field_uuid;
        Ok(())
    }
}

fn normalize_name(value: &str) -> String {
    let value = value
        .trim()
        .to_lowercase()
        .chars()
        .map(|ch| match ch {
            ' ' | '-' => '_',
            c if c.is_ascii_alphanumeric() => c,
            _ => '_',
        })
        .collect::<String>();

    value
        .split('_')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}

fn slugify(value: &str) -> String {
    let base = normalize_name(value);
    if base.is_empty() {
        return "table".to_string();
    }
    base
}

fn sanitize_sql_identifier(value: &str) -> String {
    let cleaned = value
        .trim()
        .chars()
        .map(|ch| match ch {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '_' => ch,
            _ => '_',
        })
        .collect::<String>();

    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "value".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        custom_tables::{
            dto::CreateCustomTableRequest,
            records::CustomTableRecordService,
            repository::SeaOrmCustomTableRepository,
        },
        database::query_statistics::QueryStatisticsService,
    };
    use sea_orm::{ConnectionTrait, Database, DatabaseBackend, Statement};
    use serde_json::json;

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
    async fn custom_table_fields_are_listed_in_creation_order() {
        let db = test_db().await;
        let repository = SeaOrmCustomTableRepository::new(db);
        let service = CustomTableService::new(repository);

        let table = service
            .create_table(CreateCustomTableRequest {
                plural_name: format!("field_order_{}", uuid::Uuid::new_v4()),
                singular_name: "record".to_string(),
                symbol: "R".to_string(),
            })
            .await
            .expect("create custom table should succeed");

        for name in ["first_field", "second_field"] {
            service
                .create_field(
                    table.uuid,
                    CreateCustomFieldRequest {
                        name: name.to_string(),
                        normalized_name: None,
                        field_type: FieldType::Text,
                        is_unique: Some(false),
                        is_required: Some(false),
                        props: None,
                    },
                )
                .await
                .expect("field should be created");
        }

        let fields = service
            .list_fields_by_table_uuid(table.uuid)
            .await
            .expect("fields should be listed");
        let names = fields
            .iter()
            .map(|field| field.normalized_name.as_str())
            .collect::<Vec<_>>();

        assert_eq!(names, ["id", "first_field", "second_field"]);

        service
            .delete_table(table.uuid)
            .await
            .expect("table cleanup should succeed");
    }

    #[tokio::test]
    async fn custom_table_clients_crud_round_trip() {
        let db = test_db().await;
        let repository = SeaOrmCustomTableRepository::new(db.clone());
        let service = CustomTableService::new(repository.clone());
        let records = CustomTableRecordService::new(repository.clone(), QueryStatisticsService::new(db.clone()));

        let table_name = format!("clients_{}", uuid::Uuid::new_v4());
        let table = service
            .create_table(CreateCustomTableRequest {
                plural_name: table_name.clone(),
                singular_name: "client".to_string(),
                symbol: "C".to_string(),
            })
            .await
            .expect("create custom table should succeed");

        let first_name = service
            .create_field(
                table.uuid,
                CreateCustomFieldRequest {
                    name: "first_name".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Text,
                    is_unique: Some(false),
                    is_required: Some(true),
                    props: Some(json!({ "min_length": 2, "max_length": 50 })),
                },
            )
            .await
            .expect("first_name field should be created");

        let email = service
            .create_field(
                table.uuid,
                CreateCustomFieldRequest {
                    name: "email".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Text,
                    is_unique: Some(true),
                    is_required: Some(true),
                    props: Some(json!({ "min_length": 5, "max_length": 255 })),
                },
            )
            .await
            .expect("email field should be created");

        let age = service
            .create_field(
                table.uuid,
                CreateCustomFieldRequest {
                    name: "age".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Number,
                    is_unique: Some(false),
                    is_required: Some(true),
                    props: Some(json!({ "min": 0, "max": 120 })),
                },
            )
            .await
            .expect("age field should be created");

        let _ = (first_name, email, age);

        let created = records
            .create_record(
                table.uuid,
                json!({
                    "first_name": "Alice",
                    "email": "alice@example.com",
                    "age": 31
                }),
            )
            .await
            .expect("record should be inserted");

        assert!(created.id.as_i64().is_some());
        assert_eq!(created.values["id"], created.id);
        let record_id = created.id.to_string();

        assert_eq!(created.values["first_name"], "Alice");
        assert_eq!(created.values["email"], "alice@example.com");
        assert_eq!(created.values["age"], 31);

        let listed = records
            .list_records_by_table(table.uuid, None, None, None)
            .await
            .expect("list should return records");
        assert_eq!(listed.records.len(), 1);
        assert_eq!(listed.total, 1);

        let next_page = records
            .list_records_by_table(table.uuid, None, Some(1), Some(1))
            .await
            .expect("paginated list should return records");
        assert!(next_page.records.is_empty());
        assert_eq!(next_page.total, 1);

        let fetched = records
            .get_record(table.uuid, record_id.clone(), None)
            .await
            .expect("get by id should work");
        assert_eq!(fetched.id, created.id);

        let updated = records
            .update_record(
                table.uuid,
                record_id.clone(),
                json!({
                    "first_name": "Alicia",
                    "email": "alice@example.com",
                    "age": 32
                }),
            )
            .await
            .expect("record should update");
        assert_eq!(updated.values["first_name"], "Alicia");
        assert_eq!(updated.values["email"], "alice@example.com");
        assert_eq!(updated.values["age"], 32);

        records
            .delete_record(table.uuid, record_id)
            .await
            .expect("record should be deleted");

        let empty = records
            .list_records_by_table(table.uuid, None, None, None)
            .await
            .expect("listing after delete should still work");
        assert!(empty.records.is_empty());
        assert_eq!(empty.total, 0);

        service
            .delete_table(table.uuid)
            .await
            .expect("table cleanup should succeed");
    }

    #[tokio::test]
    async fn custom_table_records_sort_text_ids_numerically_descending() {
        let db = test_db().await;
        let repository = SeaOrmCustomTableRepository::new(db.clone());
        let service = CustomTableService::new(repository.clone());
        let records = CustomTableRecordService::new(repository, QueryStatisticsService::new(db.clone()));

        let table = service
            .create_table(CreateCustomTableRequest {
                plural_name: format!("record_order_{}", uuid::Uuid::new_v4()),
                singular_name: "record".to_string(),
                symbol: "R".to_string(),
            })
            .await
            .expect("create custom table should succeed");

        for _ in 0..13 {
            records
                .create_record(table.uuid, json!({}))
                .await
                .expect("record should be inserted");
        }

        let safe_table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));
        db.execute(Statement::from_string(
            DatabaseBackend::Postgres,
            format!("ALTER TABLE {safe_table_name} ALTER COLUMN id DROP IDENTITY"),
        ))
        .await
        .expect("identity should be removed for legacy schema simulation");
        db.execute(Statement::from_string(
            DatabaseBackend::Postgres,
            format!(
                "ALTER TABLE {safe_table_name} ALTER COLUMN id TYPE TEXT USING id::text"
            ),
        ))
        .await
        .expect("id column should be converted to text");

        let listed = records
            .list_records_by_table(table.uuid, None, None, None)
            .await
            .expect("list should return records");
        let ids = listed
            .records
            .iter()
            .map(|record| record.id.as_i64().unwrap())
            .collect::<Vec<_>>();

        assert_eq!(ids, (1..=13).rev().collect::<Vec<_>>());

        service
            .delete_table(table.uuid)
            .await
            .expect("table cleanup should succeed");
    }

    #[tokio::test]
    async fn optional_select_field_accepts_null_on_create_and_update() {
        let db = test_db().await;
        let repository = SeaOrmCustomTableRepository::new(db.clone());
        let service = CustomTableService::new(repository.clone());
        let records = CustomTableRecordService::new(repository, QueryStatisticsService::new(db.clone()));

        let table = service
            .create_table(CreateCustomTableRequest {
                plural_name: format!("optional_select_{}", uuid::Uuid::new_v4()),
                singular_name: "record".to_string(),
                symbol: "R".to_string(),
            })
            .await
            .expect("create custom table should succeed");

        service
            .create_field(
                table.uuid,
                CreateCustomFieldRequest {
                    name: "choice".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Select,
                    is_unique: Some(false),
                    is_required: Some(false),
                    props: Some(json!({ "options": ["first", "second"] })),
                },
            )
            .await
            .expect("optional select field should be created");

        let created = records
            .create_record(table.uuid, json!({ "choice": null }))
            .await
            .expect("optional select should accept null on create");
        assert_eq!(created.values["choice"], serde_json::Value::Null);

        let updated = records
            .update_record(
                table.uuid,
                created.id.to_string(),
                json!({ "choice": null }),
            )
            .await
            .expect("optional select should accept null on update");
        assert_eq!(updated.values["choice"], serde_json::Value::Null);

        records
            .create_record(table.uuid, json!({ "choice": "first" }))
            .await
            .expect("select record should be created");
        let filtered = records
            .list_records_by_table(
                table.uuid,
                Some(json!({ "choice": { "contains": "irs" } })),
                None,
                None,
            )
            .await
            .expect("select contains filter should execute in SQL");
        assert_eq!(filtered.records.len(), 1);

        service
            .delete_table(table.uuid)
            .await
            .expect("table cleanup should succeed");
    }

    #[tokio::test]
    async fn multiselect_values_round_trip_as_jsonb_arrays() {
        let db = test_db().await;
        let repository = SeaOrmCustomTableRepository::new(db.clone());
        let service = CustomTableService::new(repository.clone());
        let records = CustomTableRecordService::new(repository, QueryStatisticsService::new(db.clone()));

        let table = service
            .create_table(CreateCustomTableRequest {
                plural_name: format!("multiselect_values_{}", uuid::Uuid::new_v4()),
                singular_name: "record".to_string(),
                symbol: "R".to_string(),
            })
            .await
            .expect("create custom table should succeed");

        service
            .create_field(
                table.uuid,
                CreateCustomFieldRequest {
                    name: "selection".to_string(),
                    normalized_name: None,
                    field_type: FieldType::MultiSelect,
                    is_unique: Some(false),
                    is_required: Some(true),
                    props: Some(json!({ "options": ["first", "second"] })),
                },
            )
            .await
            .expect("multiselect field should be created");

        let created = records
            .create_record(table.uuid, json!({ "selection": ["first", "second"] }))
            .await
            .expect("multiselect array should be inserted as JSONB");
        assert_eq!(created.values["selection"], json!(["first", "second"]));

        let updated = records
            .update_record(
                table.uuid,
                created.id.to_string(),
                json!({ "selection": ["second"] }),
            )
            .await
            .expect("multiselect array should be updated as JSONB");
        assert_eq!(updated.values["selection"], json!(["second"]));

        let filtered = records
            .list_records_by_table(
                table.uuid,
                Some(json!({ "selection": { "contains": "second" } })),
                None,
                None,
            )
            .await
            .expect("multiselect contains filter should execute in SQL");
        assert_eq!(filtered.records.len(), 1);

        service
            .delete_table(table.uuid)
            .await
            .expect("table cleanup should succeed");
    }

    #[tokio::test]
    async fn relation_fields_store_and_return_numeric_record_ids() {
        let db = test_db().await;
        let repository = SeaOrmCustomTableRepository::new(db.clone());
        let service = CustomTableService::new(repository.clone());
        let records = CustomTableRecordService::new(repository, QueryStatisticsService::new(db.clone()));

        let target_table = service
            .create_table(CreateCustomTableRequest {
                plural_name: format!("relation_target_{}", uuid::Uuid::new_v4()),
                singular_name: "target".to_string(),
                symbol: "T".to_string(),
            })
            .await
            .expect("target table should be created");
        let source_table = service
            .create_table(CreateCustomTableRequest {
                plural_name: format!("relation_source_{}", uuid::Uuid::new_v4()),
                singular_name: "source".to_string(),
                symbol: "S".to_string(),
            })
            .await
            .expect("source table should be created");

        let target_record = records
            .create_record(target_table.uuid, json!({}))
            .await
            .expect("target record should be created");

        service
            .create_field(
                source_table.uuid,
                CreateCustomFieldRequest {
                    name: "related_record".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Relation,
                    is_unique: Some(false),
                    is_required: Some(true),
                    props: Some(json!({ "table_uuid": target_table.uuid })),
                },
            )
            .await
            .expect("relation field should be created");

        let source_record = records
            .create_record(
                source_table.uuid,
                json!({ "related_record": target_record.id }),
            )
            .await
            .expect("relation should store the target record ID");
        assert_eq!(source_record.values["related_record"], target_record.id);

        let filtered = records
            .list_records_by_table(
                source_table.uuid,
                Some(json!({ "related_record": target_record.id })),
                None,
                None,
            )
            .await
            .expect("relation should filter by numeric record ID");
        assert_eq!(filtered.records.len(), 1);
        assert_eq!(filtered.records[0].id, source_record.id);

        service
            .delete_table(source_table.uuid)
            .await
            .expect("source table cleanup should succeed");
        service
            .delete_table(target_table.uuid)
            .await
            .expect("target table cleanup should succeed");
    }

    #[tokio::test]
    async fn uuid_contains_filter_searches_uuid_as_text() {
        let db = test_db().await;
        let repository = SeaOrmCustomTableRepository::new(db.clone());
        let service = CustomTableService::new(repository.clone());
        let records = CustomTableRecordService::new(repository, QueryStatisticsService::new(db.clone()));

        let table = service
            .create_table(CreateCustomTableRequest {
                plural_name: format!("uuid_contains_{}", uuid::Uuid::new_v4()),
                singular_name: "record".to_string(),
                symbol: "R".to_string(),
            })
            .await
            .expect("custom table should be created");

        service
            .create_field(
                table.uuid,
                CreateCustomFieldRequest {
                    name: "mon_uuid".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Uuid,
                    is_unique: Some(false),
                    is_required: Some(true),
                    props: None,
                },
            )
            .await
            .expect("UUID field should be created");

        let expected_uuid =
            uuid::Uuid::parse_str("aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa").unwrap();
        records
            .create_record(table.uuid, json!({ "mon_uuid": expected_uuid }))
            .await
            .expect("record should be created");

        let filtered = records
            .list_records_by_table(
                table.uuid,
                Some(json!({ "mon_uuid": { "contains": "aaaa" } })),
                None,
                None,
            )
            .await
            .expect("partial UUID search should not produce a UUID cast error");
        assert_eq!(filtered.records.len(), 1);

        service
            .delete_table(table.uuid)
            .await
            .expect("table cleanup should succeed");
    }

    #[tokio::test]
    async fn custom_table_clients_partial_update_only_changes_provided_fields() {
        let db = test_db().await;
        let repository = SeaOrmCustomTableRepository::new(db.clone());
        let service = CustomTableService::new(repository.clone());
        let records = CustomTableRecordService::new(repository.clone(), QueryStatisticsService::new(db.clone()));

        let table_name = format!("clients_partial_update_{}", uuid::Uuid::new_v4());
        let table = service
            .create_table(CreateCustomTableRequest {
                plural_name: table_name.clone(),
                singular_name: "client".to_string(),
                symbol: "C".to_string(),
            })
            .await
            .expect("create custom table should succeed");

        service
            .create_field(
                table.uuid,
                CreateCustomFieldRequest {
                    name: "first_name".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Text,
                    is_unique: Some(false),
                    is_required: Some(true),
                    props: Some(json!({ "min_length": 2, "max_length": 50 })),
                },
            )
            .await
            .expect("first_name field should be created");

        service
            .create_field(
                table.uuid,
                CreateCustomFieldRequest {
                    name: "email".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Text,
                    is_unique: Some(true),
                    is_required: Some(true),
                    props: Some(json!({ "min_length": 5, "max_length": 255 })),
                },
            )
            .await
            .expect("email field should be created");

        service
            .create_field(
                table.uuid,
                CreateCustomFieldRequest {
                    name: "age".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Number,
                    is_unique: Some(false),
                    is_required: Some(true),
                    props: Some(json!({ "min": 0, "max": 120 })),
                },
            )
            .await
            .expect("age field should be created");

        let created = records
            .create_record(
                table.uuid,
                json!({
                    "first_name": "Alice",
                    "email": "alice@example.com",
                    "age": 31
                }),
            )
            .await
            .expect("record should be inserted");

        assert!(created.id.as_i64().is_some());
        let record_id = created.id.to_string();

        let updated = records
            .update_record(
                table.uuid,
                record_id.clone(),
                json!({
                    "age": 35
                }),
            )
            .await
            .expect("partial update should work");

        assert_eq!(updated.values["first_name"], "Alice");
        assert_eq!(updated.values["email"], "alice@example.com");
        assert_eq!(updated.values["age"], 35);

        let fetched = records
            .get_record(table.uuid, record_id.clone(), None)
            .await
            .expect("record should still exist after partial update");
        assert_eq!(fetched.values["age"], 35);

        records
            .delete_record(table.uuid, record_id)
            .await
            .expect("record should be deleted");

        service
            .delete_table(table.uuid)
            .await
            .expect("table cleanup should succeed");
    }

    #[tokio::test]
    async fn custom_table_clients_filter_prints_filtered_rows() {
        let db = test_db().await;
        let repository = SeaOrmCustomTableRepository::new(db.clone());
        let service = CustomTableService::new(repository.clone());
        let records = CustomTableRecordService::new(repository.clone(), QueryStatisticsService::new(db.clone()));

        let table_name = format!("clients_filter_{}", uuid::Uuid::new_v4());
        let table = service
            .create_table(CreateCustomTableRequest {
                plural_name: table_name.clone(),
                singular_name: "client".to_string(),
                symbol: "C".to_string(),
            })
            .await
            .expect("create custom table should succeed");

        service
            .create_field(
                table.uuid,
                CreateCustomFieldRequest {
                    name: "first_name".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Text,
                    is_unique: Some(false),
                    is_required: Some(true),
                    props: Some(json!({ "min_length": 2, "max_length": 50 })),
                },
            )
            .await
            .expect("first_name field should be created");

        service
            .create_field(
                table.uuid,
                CreateCustomFieldRequest {
                    name: "email".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Text,
                    is_unique: Some(true),
                    is_required: Some(true),
                    props: Some(json!({ "min_length": 5, "max_length": 255 })),
                },
            )
            .await
            .expect("email field should be created");

        service
            .create_field(
                table.uuid,
                CreateCustomFieldRequest {
                    name: "age".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Number,
                    is_unique: Some(false),
                    is_required: Some(true),
                    props: Some(json!({ "min": 0, "max": 120 })),
                },
            )
            .await
            .expect("age field should be created");

        records
            .create_record(
                table.uuid,
                json!({
                    "first_name": "Alice",
                    "email": "alice@example.com",
                    "age": 31
                }),
            )
            .await
            .expect("first Alice record should be inserted");

        records
            .create_record(
                table.uuid,
                json!({
                    "first_name": "Bob",
                    "email": "bob@example.com",
                    "age": 25
                }),
            )
            .await
            .expect("Bob record should be inserted");

        records
            .create_record(
                table.uuid,
                json!({
                    "first_name": "Carla",
                    "email": "carla@example.com",
                    "age": 42
                }),
            )
            .await
            .expect("Carla record should be inserted");

        let filtered = records
            .list_records_by_table(
                table.uuid,
                Some(json!({ "age": { "$gte": 30 } })),
                None,
                None,
            )
            .await
            .expect("filtered query should work");

        println!("Filtered rows for clients table: {:#?}", filtered.records);

        assert_eq!(filtered.records.len(), 2);
        assert_eq!(filtered.total, 2);
        assert!(filtered.records
            .iter()
            .all(|record| record.values["age"].as_i64().unwrap_or(0) >= 30));

        service
            .delete_table(table.uuid)
            .await
            .expect("table cleanup should succeed");
    }

    #[tokio::test]
    async fn optional_field_values_and_all_table_records_can_be_cleared() {
        let db = test_db().await;
        let repository = SeaOrmCustomTableRepository::new(db.clone());
        let service = CustomTableService::new(repository.clone());
        let records = CustomTableRecordService::new(repository, QueryStatisticsService::new(db.clone()));

        let table = service
            .create_table(CreateCustomTableRequest {
                plural_name: format!("clear_records_{}", uuid::Uuid::new_v4()),
                singular_name: "record".to_string(),
                symbol: "R".to_string(),
            })
            .await
            .expect("create custom table should succeed");

        let optional_field = service
            .create_field(
                table.uuid,
                CreateCustomFieldRequest {
                    name: "optional_note".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Text,
                    is_unique: Some(false),
                    is_required: Some(false),
                    props: None,
                },
            )
            .await
            .expect("optional field should be created");
        let required_field = service
            .create_field(
                table.uuid,
                CreateCustomFieldRequest {
                    name: "required_note".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Text,
                    is_unique: Some(false),
                    is_required: Some(true),
                    props: None,
                },
            )
            .await
            .expect("required field should be created");

        records
            .create_record(
                table.uuid,
                json!({
                    "optional_note": "clear me",
                    "required_note": "keep required fields valid"
                }),
            )
            .await
            .expect("record should be created");

        records
            .clear_field_values(table.uuid, optional_field.uuid)
            .await
            .expect("optional field values should be cleared");
        let listed = records
            .list_records_by_table(table.uuid, None, None, None)
            .await
            .expect("records should remain after clearing one field");
        assert_eq!(listed.total, 1);
        assert_eq!(listed.records[0].values["optional_note"], serde_json::Value::Null);

        assert!(records
            .clear_field_values(table.uuid, required_field.uuid)
            .await
            .is_err());

        records
            .clear_records(table.uuid)
            .await
            .expect("all records should be cleared");
        let listed = records
            .list_records_by_table(table.uuid, None, None, None)
            .await
            .expect("empty table should still be queryable");
        assert_eq!(listed.total, 0);
        assert!(listed.records.is_empty());

        service
            .delete_table(table.uuid)
            .await
            .expect("table cleanup should succeed");
    }

    #[tokio::test]
    async fn relation_filters_match_related_fields_and_preserve_id_equality() {
        let db = test_db().await;
        let repository = SeaOrmCustomTableRepository::new(db.clone());
        let service = CustomTableService::new(repository.clone());
        let records = CustomTableRecordService::new(repository, QueryStatisticsService::new(db.clone()));

        let people_table = service
            .create_table(CreateCustomTableRequest {
                plural_name: format!("relation_filter_people_{}", uuid::Uuid::new_v4()),
                singular_name: "person".to_string(),
                symbol: "P".to_string(),
            })
            .await
            .expect("create related table should succeed");
        let name_field = service
            .create_field(
                people_table.uuid,
                CreateCustomFieldRequest {
                    name: "full_name".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Text,
                    is_unique: Some(false),
                    is_required: Some(true),
                    props: None,
                },
            )
            .await
            .expect("related name field should be created");
        let _private_field = service
            .create_field(
                people_table.uuid,
                CreateCustomFieldRequest {
                    name: "private_note".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Text,
                    is_unique: Some(false),
                    is_required: Some(false),
                    props: None,
                },
            )
            .await
            .expect("second related field should be created");

        service
            .update_relation_metadata(
                people_table.uuid,
                UpdateCustomTableRelationMetadataRequest {
                    relation_display_fields: None,
                    relation_filter_fields: Some(vec![name_field.uuid]),
                },
            )
            .await
            .expect("related filter field should be configured");

        let person = records
            .create_record(people_table.uuid, json!({ "full_name": "Alice Martin" }))
            .await
            .expect("related record should be created");

        let orders_table = service
            .create_table(CreateCustomTableRequest {
                plural_name: format!("relation_filter_orders_{}", uuid::Uuid::new_v4()),
                singular_name: "order".to_string(),
                symbol: "O".to_string(),
            })
            .await
            .expect("create source table should succeed");
        service
            .create_field(
                orders_table.uuid,
                CreateCustomFieldRequest {
                    name: "person".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Relation,
                    is_unique: Some(false),
                    is_required: Some(true),
                    props: Some(json!({ "table_uuid": people_table.uuid })),
                },
            )
            .await
            .expect("relation field should be created");
        records
            .create_record(
                orders_table.uuid,
                json!({ "person": person.id }),
            )
            .await
            .expect("source record should be created");

        let by_related_field = records
            .list_records_by_table(
                orders_table.uuid,
                Some(json!({
                    "person": {
                        "full_name": { "contains": "alice" }
                    }
                })),
                None,
                None,
            )
            .await
            .expect("related field filter should run in SQL");
        assert_eq!(by_related_field.total, 1);

        let by_related_id = records
            .list_records_by_table(
                orders_table.uuid,
                Some(json!({ "person": { "eq": person.id } })),
                None,
                None,
            )
            .await
            .expect("relation equality filter should still work");
        assert_eq!(by_related_id.total, 1);

        assert!(records
            .list_records_by_table(
                orders_table.uuid,
                Some(json!({
                    "person": {
                        "private_note": { "contains": "secret" }
                    }
                })),
                None,
                None,
            )
            .await
            .is_err());

        service
            .delete_table(orders_table.uuid)
            .await
            .expect("source table cleanup should succeed");
        service
            .delete_table(people_table.uuid)
            .await
            .expect("related table cleanup should succeed");

    }

    #[tokio::test]
    async fn enabled_line_management_deletes_removed_related_records_on_update() {
        let db = test_db().await;
        let repository = SeaOrmCustomTableRepository::new(db.clone());
        let service = CustomTableService::new(repository.clone());
        let records = CustomTableRecordService::new(repository, QueryStatisticsService::new(db.clone()));

        let details_table = service
            .create_table(CreateCustomTableRequest {
                plural_name: format!("managed_details_{}", uuid::Uuid::new_v4()),
                singular_name: "managed_detail".to_string(),
                symbol: "D".to_string(),
            })
            .await
            .expect("nested table should be created");
        let detail_description_field = service
            .create_field(
                details_table.uuid,
                CreateCustomFieldRequest {
                    name: "description".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Text,
                    is_unique: Some(false),
                    is_required: Some(false),
                    props: None,
                },
            )
            .await
            .expect("nested description field should be created");

        let lines_table = service
            .create_table(CreateCustomTableRequest {
                plural_name: format!("managed_lines_{}", uuid::Uuid::new_v4()),
                singular_name: "managed_line".to_string(),
                symbol: "L".to_string(),
            })
            .await
            .expect("related table should be created");
        let description_field = service
            .create_field(
                lines_table.uuid,
                CreateCustomFieldRequest {
                    name: "description".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Text,
                    is_unique: Some(false),
                    is_required: Some(false),
                    props: None,
                },
            )
            .await
            .expect("line description field should be created");
        service
            .create_field(
                lines_table.uuid,
                CreateCustomFieldRequest {
                    name: "details".to_string(),
                    normalized_name: None,
                    field_type: FieldType::RelationMultiple,
                    is_unique: Some(false),
                    is_required: Some(false),
                    props: Some(json!({
                        "table_uuid": details_table.uuid,
                        "line_management": {
                            "enabled": true,
                            "columns": [{
                                "label": "Description",
                                "fields": [{
                                    "field_uuid": detail_description_field.uuid
                                }]
                            }]
                        }
                    })),
                },
            )
            .await
            .expect("nested managed relation field should be created");

        let invoices_table = service
            .create_table(CreateCustomTableRequest {
                plural_name: format!("managed_invoices_{}", uuid::Uuid::new_v4()),
                singular_name: "managed_invoice".to_string(),
                symbol: "I".to_string(),
            })
            .await
            .expect("parent table should be created");
        service
            .create_field(
                invoices_table.uuid,
                CreateCustomFieldRequest {
                    name: "lines".to_string(),
                    normalized_name: None,
                    field_type: FieldType::RelationMultiple,
                    is_unique: Some(false),
                    is_required: Some(false),
                    props: Some(json!({
                        "table_uuid": lines_table.uuid,
                        "line_management": {
                            "enabled": true,
                            "columns": [{
                                "label": "Description",
                                "fields": [{
                                    "field_uuid": description_field.uuid
                                }]
                            }]
                        }
                    })),
                },
            )
            .await
            .expect("managed relation field should be created");

        let removed_line = records
            .create_record(
                lines_table.uuid,
                json!({
                    "description": "removed",
                    "details": [{ "description": "nested detail" }]
                }),
            )
            .await
            .expect("removed line should be created");
        let nested_detail_id = removed_line.values["details"][0].as_i64().unwrap();
        let kept_line = records
            .create_record(lines_table.uuid, json!({ "description": "kept" }))
            .await
            .expect("kept line should be created");
        let invoice = records
            .create_record(
                invoices_table.uuid,
                json!({ "lines": [removed_line.id, kept_line.id] }),
            )
            .await
            .expect("invoice should be created with linked lines");

        let updated_invoice = records
            .update_record(
                invoices_table.uuid,
                invoice.id.to_string(),
                json!({
                    "lines": [
                        kept_line.id,
                        { "description": "new line" }
                    ]
                }),
            )
            .await
            .expect("invoice lines should be updated");

        assert_eq!(updated_invoice.values["lines"].as_array().unwrap().len(), 2);
        assert!(records
            .get_record(lines_table.uuid, removed_line.id.to_string(), None)
            .await
            .is_err());
        assert!(records
            .get_record(details_table.uuid, nested_detail_id.to_string(), None)
            .await
            .is_err());
        assert!(records
            .get_record(lines_table.uuid, kept_line.id.to_string(), None)
            .await
            .is_ok());

        service
            .delete_table(invoices_table.uuid)
            .await
            .expect("parent table should be deleted");
        service
            .delete_table(lines_table.uuid)
            .await
            .expect("related table should be deleted");
        service
            .delete_table(details_table.uuid)
            .await
            .expect("nested table should be deleted");
    }

    #[tokio::test]
    async fn relation_multiple_round_trips_and_filters_linked_records() {
        let db = test_db().await;
        let repository = SeaOrmCustomTableRepository::new(db.clone());
        let service = CustomTableService::new(repository.clone());
        let records = CustomTableRecordService::new(repository, QueryStatisticsService::new(db.clone()));

        let people_table = service
            .create_table(CreateCustomTableRequest {
                plural_name: format!("relation_multiple_people_{}", uuid::Uuid::new_v4()),
                singular_name: "person".to_string(),
                symbol: "P".to_string(),
            })
            .await
            .expect("related table should be created");
        let name_field = service
            .create_field(
                people_table.uuid,
                CreateCustomFieldRequest {
                    name: "name".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Text,
                    is_unique: Some(false),
                    is_required: Some(true),
                    props: None,
                },
            )
            .await
            .expect("related name field should be created");
        service
            .update_relation_metadata(
                people_table.uuid,
                UpdateCustomTableRelationMetadataRequest {
                    relation_display_fields: None,
                    relation_filter_fields: Some(vec![name_field.uuid]),
                },
            )
            .await
            .expect("related filter field should be configured");

        let alice = records
            .create_record(people_table.uuid, json!({ "name": "Alice Martin" }))
            .await
            .expect("Alice should be created");
        let bob = records
            .create_record(people_table.uuid, json!({ "name": "Bob Martin" }))
            .await
            .expect("Bob should be created");
        let alice_id = alice.id.as_i64().expect("Alice ID should be numeric");
        let bob_id = bob.id.as_i64().expect("Bob ID should be numeric");

        let source_table = service
            .create_table(CreateCustomTableRequest {
                plural_name: format!("relation_multiple_source_{}", uuid::Uuid::new_v4()),
                singular_name: "source".to_string(),
                symbol: "S".to_string(),
            })
            .await
            .expect("source table should be created");
        let label_field = service
            .create_field(
                source_table.uuid,
                CreateCustomFieldRequest {
                    name: "label".to_string(),
                    normalized_name: None,
                    field_type: FieldType::Text,
                    is_unique: Some(false),
                    is_required: Some(true),
                    props: None,
                },
            )
            .await
            .expect("required parent field should be created");
        let people_field = service
            .create_field(
                source_table.uuid,
                CreateCustomFieldRequest {
                    name: "people".to_string(),
                    normalized_name: None,
                    field_type: FieldType::RelationMultiple,
                    is_unique: Some(false),
                    is_required: Some(false),
                    props: Some(json!({ "table_uuid": people_table.uuid })),
                },
            )
            .await
            .expect("relation_multiple field should be created");
        let line_management_props = json!({
            "table_uuid": people_table.uuid,
            "line_management": {
                "enabled": false,
                "columns": [{
                    "label": "Description",
                    "fields": [{
                        "field_uuid": name_field.uuid,
                        "hidden": true
                    }]
                }],
                "footer_field_uuid": name_field.uuid
            }
        });
        let people_field = service
            .update_field(
                people_field.uuid,
                None,
                None,
                None,
                None,
                Some(line_management_props),
            )
            .await
            .expect("line-management props should be accepted on field update");
        assert_eq!(
            people_field.props["line_management"]["columns"][0]["fields"][0]["hidden"],
            json!(true)
        );

        let invalid_line_management_props = json!({
            "table_uuid": people_table.uuid,
            "line_management": {
                "enabled": true,
                "columns": [{
                    "label": "Wrong table",
                    "fields": [{ "field_uuid": label_field.uuid }]
                }]
            }
        });
        assert!(service
            .update_field(
                people_field.uuid,
                None,
                None,
                None,
                None,
                Some(invalid_line_management_props)
            )
            .await
            .is_err());

        let failed_nested_create = records
            .create_record(
                source_table.uuid,
                json!({ "people": [{ "name": "Rolled back" }] }),
            )
            .await;
        assert!(failed_nested_create.is_err());
        let related_after_rollback = records
            .list_records_by_table(people_table.uuid, None, None, None)
            .await
            .expect("related table should remain queryable after rollback");
        assert_eq!(related_after_rollback.total, 2);

        let source_record = records
            .create_record(
                source_table.uuid,
                json!({ "label": "Parent", "people": [alice_id, bob_id] }),
            )
            .await
            .expect("linked record should be created");
        assert_eq!(source_record.values["people"], json!([alice_id, bob_id]));

        let contains_filter = records
            .list_records_by_table(
                source_table.uuid,
                Some(json!({ "people": { "contains": alice_id } })),
                None,
                None,
            )
            .await
            .expect("contains filter should use relation links");
        assert_eq!(contains_filter.total, 1);

        let in_filter = records
            .list_records_by_table(
                source_table.uuid,
                Some(json!({ "people": { "in": [bob_id] } })),
                None,
                None,
            )
            .await
            .expect("in filter should use relation links");
        assert_eq!(in_filter.total, 1);

        let nested_filter = records
            .list_records_by_table(
                source_table.uuid,
                Some(json!({
                    "people": {
                        "name": { "contains": "alice" }
                    }
                })),
                None,
                None,
            )
            .await
            .expect("nested filter should match any linked record");
        assert_eq!(nested_filter.total, 1);

        let updated = records
            .update_record(
                source_table.uuid,
                source_record.id.to_string(),
                json!({ "people": [bob_id] }),
            )
            .await
            .expect("relation links should update");
        assert_eq!(updated.values["people"], json!([bob_id]));

        let removed_link_filter = records
            .list_records_by_table(
                source_table.uuid,
                Some(json!({ "people": { "contains": alice_id } })),
                None,
                None,
            )
            .await
            .expect("updated relation link should be reflected in filters");
        assert_eq!(removed_link_filter.total, 0);

        assert!(records
            .update_record(
                source_table.uuid,
                source_record.id.to_string(),
                json!({
                    "people": [{ "id": alice_id, "name": "Unauthorized edit" }]
                }),
            )
            .await
            .is_err());
        let unchanged_alice = records
            .get_record(people_table.uuid, alice_id.to_string(), None)
            .await
            .expect("unlinked person should remain available");
        assert_eq!(unchanged_alice.values["name"], "Alice Martin");

        let updated_through_relation = records
            .update_record(
                source_table.uuid,
                source_record.id.to_string(),
                json!({
                    "people": [{ "id": bob_id, "name": "Robert Martin" }]
                }),
            )
            .await
            .expect("linked record should be editable through the relation");
        assert_eq!(updated_through_relation.values["people"], json!([bob_id]));
        let updated_person = records
            .get_record(people_table.uuid, bob_id.to_string(), None)
            .await
            .expect("updated related record should be returned");
        assert_eq!(updated_person.values["name"], "Robert Martin");

        records
            .clear_field_values(source_table.uuid, people_field.uuid)
            .await
            .expect("optional relation_multiple values should clear");
        let cleared = records
            .get_record(source_table.uuid, source_record.id.to_string(), None)
            .await
            .expect("cleared relation_multiple record should still be available");
        assert_eq!(cleared.values["people"], serde_json::Value::Null);
        let cleared_link_filter = records
            .list_records_by_table(
                source_table.uuid,
                Some(json!({ "people": { "contains": bob_id } })),
                None,
                None,
            )
            .await
            .expect("cleared relation links should no longer match");
        assert_eq!(cleared_link_filter.total, 0);

        let created_from_relation = records
            .create_record(
                source_table.uuid,
                json!({
                    "label": "Created from relation",
                    "people": [{ "name": "Charlie Martin" }]
                }),
            )
            .await
            .expect("relation object should create and link a related record");
        let created_person_id = created_from_relation.values["people"][0]
            .as_i64()
            .expect("new related ID should be numeric");
        let created_person = records
            .get_record(people_table.uuid, created_person_id.to_string(), None)
            .await
            .expect("new related record should exist");
        assert_eq!(created_person.values["name"], "Charlie Martin");

        assert!(
            records
                .create_record(
                    source_table.uuid,
                    json!({ "label": "Duplicate", "people": [alice_id, alice_id] }),
                )
                .await
                .is_err()
        );

        let link_count = db
            .query_one(Statement::from_string(
                DatabaseBackend::Postgres,
                format!(
                    "SELECT COUNT(*) AS count FROM relation_multiple_values WHERE field_uuid = '{}'",
                    people_field.uuid
                ),
            ))
            .await
            .expect("relation link count should be queried")
            .expect("relation link count should be returned");
        let link_count: i64 = link_count
            .try_get("", "count")
            .expect("relation link count should be an integer");
        assert_eq!(link_count, 1);

        service
            .delete_field(people_field.uuid)
            .await
            .expect("deleting relation_multiple field should remove its links");
        let remaining_links = db
            .query_one(Statement::from_string(
                DatabaseBackend::Postgres,
                format!(
                    "SELECT COUNT(*) AS count FROM relation_multiple_values WHERE field_uuid = '{}'",
                    people_field.uuid
                ),
            ))
            .await
            .expect("remaining relation links should be queried")
            .expect("remaining relation link count should be returned");
        let remaining_links: i64 = remaining_links
            .try_get("", "count")
            .expect("remaining relation link count should be an integer");
        assert_eq!(remaining_links, 0);

        service
            .delete_table(source_table.uuid)
            .await
            .expect("source table cleanup should succeed");
        service
            .delete_table(people_table.uuid)
            .await
            .expect("related table cleanup should succeed");
    }
}
