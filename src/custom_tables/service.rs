use crate::{
    custom_tables::{
        dto::{
            CreateCustomFieldRequest, CreateCustomTableRequest, CustomFieldResponse,
            CustomTableResponse, UpdateCustomTableRelationMetadataRequest,
            UpdateCustomTableRequest,
        },
        field_type::{FieldLifecycleEvent, FieldType, FieldTypeRegistry},
        repository::CustomTableRepository,
    },
    entities::custom_table_fields,
    error::AppError,
};
use sea_orm::{
    sqlx, ConnectionTrait, DatabaseBackend, DatabaseTransaction, DbErr, RuntimeErr, SqlxError,
    Statement, TransactionTrait,
};
use std::ops::Deref;

use std::{fmt::format, str::FromStr};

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

        let table = self
            .repository
            .create_table(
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

    pub async fn update_table(
        &self,
        uuid: uuid::Uuid,
        payload: UpdateCustomTableRequest,
    ) -> Result<CustomTableResponse, AppError> {
        let model = self
            .repository
            .find_table_by_uuid(uuid)
            .await?
            .ok_or(AppError::Validation(format!("table {} not found", uuid)))?;

        let plural_name = payload.plural_name.map(|v| v.trim().to_string());
        let singular_name = payload.singular_name.map(|v| v.trim().to_string());
        let symbol = payload.symbol.map(|v| v.trim().to_string());

        let normalized_name = plural_name
            .clone()
            .map(|value| normalize_name(&value))
            .or(Some(model.normalized_name.clone()));
        let slug = normalized_name.clone().map(|value| slugify(&value));

        let table = self
            .repository
            .update_table(
                model,
                plural_name,
                singular_name,
                symbol,
                normalized_name,
                slug,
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

        let normalized_name = payload
            .normalized_name
            .unwrap_or_else(|| normalize_name(name));
        if payload.field_type == FieldType::Id && normalized_name != "id" {
            return Err(AppError::Validation(
                "the id field type is reserved for the id column".to_string(),
            ));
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

    pub async fn update_field(
        &self,
        field_uuid: uuid::Uuid,
        name: Option<String>,
        field_type: Option<FieldType>,
        is_unique: Option<bool>,
        is_required: Option<bool>,
        props: Option<serde_json::Value>,
    ) -> Result<CustomFieldResponse, AppError> {
        let field = self
            .repository
            .find_field_by_uuid(field_uuid)
            .await?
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

        let old_props = field.props.clone();
        let next_props = props.clone().unwrap_or_else(|| field.props.clone());

        if let Some(field_type) = &field_type {
            FieldTypeRegistry::run_hook(
                field_type.as_str(),
                FieldLifecycleEvent::BeforeUpdate,
                Some(&old_props),
                &next_props,
            )
            .map_err(|err| AppError::Validation(err.to_string()))?;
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

        if target_required && !field.is_required {
            self.ensure_required_field_is_safe_for_table(
                field.table_uuid,
                &next_normalized
                    .clone()
                    .unwrap_or_else(|| field.normalized_name.clone()),
            )
            .await?;
        }

        let transaction = self.repository.db().begin().await?;

        let updated = self
            .repository
            .update_field(
                Some(&transaction),
                field,
                next_name,
                next_normalized,
                field_type.map(|t| t.as_str().to_string()),
                is_unique,
                is_required,
                props,
            )
            .await?;

        let response = CustomFieldResponse::from(updated.clone());
        if let Some(field_type) = &field_type {
            field_type
                .after_update(&old_props, &response.props)
                .map_err(|err| AppError::Validation(err.to_string()))?;
        }

        self.sync_physical_field_update_in_tx(&transaction, field_uuid, &response, &previous_field)
            .await?;

        transaction.commit().await?;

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

        let props = field.props.clone();
        let field_type = FieldType::from_str(field.r#type.as_str())
            .map_err(|err| AppError::Validation(err.to_string()))?;

        field_type
            .before_delete(&props)
            .map_err(|err| AppError::Validation(err.to_string()))?;

        self.repository.delete_field(field_uuid).await?;

        field_type
            .after_delete(&props)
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

        self.repository
            .db()
            .execute(Statement::from_string(
                DatabaseBackend::Postgres,
                format!("ALTER TABLE {safe_table_name} DROP COLUMN IF EXISTS {safe_column_name};"),
            ))
            .await
            .map_err(AppError::from)?;

        Ok(())
    }

    async fn sync_physical_field_update(
        &self,
        field_uuid: uuid::Uuid,
        response: &CustomFieldResponse,
        previous: &crate::entities::custom_table_fields::Model,
    ) -> Result<(), AppError> {
        let table = self
            .repository
            .find_table_by_uuid(previous.table_uuid)
            .await?
            .ok_or(AppError::Validation(format!(
                "table {} not found",
                previous.table_uuid
            )))?;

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

        if previous.is_required != response.is_required {
            if response.is_required {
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
        }

        let _ = field_uuid;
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
            "ALTER TABLE custom_table_{} ADD COLUMN IF NOT EXISTS {safe_column_name} {sql_type}{identity_clause} {nullability}{unique_clause};",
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
        let normalized = normalize_name(field_name);
        if normalized == "id" {
            return Ok(());
        }

        let table = self
            .repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or(AppError::Validation(format!(
                "table {} not found",
                table_uuid
            )))?;

        let table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));
        let column_name = sanitize_sql_identifier(field_name);

        let exists_sql = format!(
            "SELECT 1 FROM information_schema.columns WHERE table_schema = current_schema() AND table_name = '{table_name}' AND column_name = '{column_name}' LIMIT 1;"
        );
        let exists = self
            .repository
            .db()
            .query_one(Statement::from_string(
                DatabaseBackend::Postgres,
                exists_sql,
            ))
            .await
            .map_err(AppError::from)?;

        if exists.is_none() {
            return Ok(());
        }

        let count_sql = format!(
            "SELECT COUNT(*) AS count FROM {table_name} WHERE {column_name} IS NULL OR {column_name} = ''",
        );

        let row = self
            .repository
            .db()
            .query_one(Statement::from_string(DatabaseBackend::Postgres, count_sql))
            .await
            .map_err(AppError::from)?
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
            "ALTER TABLE custom_table_{} ADD COLUMN {safe_column_name} {sql_type}{identity_clause} {nullability}{unique_clause};",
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
        let table = self
            .repository
            .find_table_by_uuid(previous.table_uuid)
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
    use crate::custom_tables::{
        dto::CreateCustomTableRequest, records::CustomTableRecordService,
        repository::SeaOrmCustomTableRepository,
    };
    use sea_orm::Database;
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
        let records = CustomTableRecordService::new(repository.clone());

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
            .get_record(table.uuid, record_id.clone())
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
        let records = CustomTableRecordService::new(repository);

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
        let records = CustomTableRecordService::new(repository);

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
        let records = CustomTableRecordService::new(repository);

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
        let repository = SeaOrmCustomTableRepository::new(db);
        let service = CustomTableService::new(repository.clone());
        let records = CustomTableRecordService::new(repository);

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
        let repository = SeaOrmCustomTableRepository::new(db);
        let service = CustomTableService::new(repository.clone());
        let records = CustomTableRecordService::new(repository);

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
        let records = CustomTableRecordService::new(repository.clone());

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
            .get_record(table.uuid, record_id.clone())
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
        let records = CustomTableRecordService::new(repository.clone());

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
        let repository = SeaOrmCustomTableRepository::new(db);
        let service = CustomTableService::new(repository.clone());
        let records = CustomTableRecordService::new(repository);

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
}
