use std::{
    collections::{HashMap, HashSet},
    str::FromStr,
};

use sea_orm::{
    ConnectionTrait, DatabaseBackend, DatabaseTransaction, Statement, TransactionTrait,
};
use serde_json::Value;
use uuid::Uuid;

use crate::{
    custom_tables::{
        field_type::{validate_field_name, FieldFilterOperator, FieldType},
        field_types::resolve_field_definition,
        repository::CustomTableRepository,
    },
    entities::custom_table_fields,
    error::AppError,
};

#[derive(Clone, Debug, Default)]
pub struct CustomTableRecordService<R> {
    repository: R,
}

impl<R> CustomTableRecordService<R>
where
    R: CustomTableRepository,
{
    pub fn new(repository: R) -> Self {
        Self { repository }
    }

    pub async fn list_records_by_table(
        &self,
        table_uuid: Uuid,
        filters: Option<Value>,
        offset: Option<u64>,
        limit: Option<u64>,
    ) -> Result<CustomTableRecordsResponse, AppError> {
        let table = self
            .repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or_else(|| AppError::Validation(format!("table {} not found", table_uuid)))?;

        let fields = self
            .repository
            .list_fields_by_table_uuid(table_uuid)
            .await?;
        let safe_table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));

        let select_columns = fields
            .iter()
            .map(|field| {
                let column_name = sanitize_sql_identifier(&field.normalized_name);
                format!("{column_name}::text AS \"{column_name}\"")
            })
            .collect::<Vec<_>>();

        let where_clause = if let Some(filter_expr) = &filters {
            let relation_contexts = self
                .load_relation_filter_contexts(&fields, filter_expr)
                .await?;
            Some(build_sql_filter_expression(
                &fields,
                filter_expr,
                &relation_contexts,
                &safe_table_name,
            )?)
        } else {
            None
        };

        let mut count_sql = format!("SELECT COUNT(*) AS total FROM {safe_table_name}");
        if let Some(where_clause) = &where_clause {
            count_sql.push_str(&format!(" WHERE {where_clause}"));
        }

        let count_row = self
            .repository
            .db()
            .query_one(Statement::from_string(DatabaseBackend::Postgres, count_sql))
            .await
            .map_err(AppError::from)?
            .ok_or_else(|| {
                AppError::Database(sea_orm::DbErr::Custom(
                    "COUNT(*) query returned no result".to_string(),
                ))
            })?;
        let total: i64 = count_row.try_get("", "total").map_err(AppError::from)?;

        let mut sql = format!(
            "SELECT {} FROM {safe_table_name}",
            select_columns.join(", ")
        );
        if let Some(where_clause) = where_clause {
            sql.push_str(&format!(" WHERE {where_clause}"));
        }
        sql.push_str(" ORDER BY id::BIGINT DESC");
        if let Some(limit) = limit {
            sql.push_str(&format!(" LIMIT {limit}"));
        }
        if let Some(offset) = offset {
            sql.push_str(&format!(" OFFSET {offset}"));
        }

        let rows = self
            .repository
            .db()
            .query_all(Statement::from_string(DatabaseBackend::Postgres, sql))
            .await
            .map_err(AppError::from)?;

        let mut records = Vec::with_capacity(rows.len());
        for row in rows {
            let mut object = serde_json::Map::new();

            for field in &fields {
                let column_name = sanitize_sql_identifier(&field.normalized_name);
                let raw: Option<String> = row.try_get("", &column_name).map_err(AppError::from)?;
                let value = raw
                    .map(|raw| parse_sql_value_for_field(&field, &raw))
                    .unwrap_or(serde_json::Value::Null);

                object.insert(field.normalized_name.clone(), value);
            }

            let id = object.get("id").cloned().ok_or_else(|| {
                AppError::Database(sea_orm::DbErr::Custom(
                    "record query returned no id column".to_string(),
                ))
            })?;

            records.push(CustomTableRecordResponse {
                id,
                table_uuid,
                values: serde_json::Value::Object(object),
            });
        }

        Ok(CustomTableRecordsResponse { records, total })
    }

    pub async fn clear_records(&self, table_uuid: Uuid) -> Result<(), AppError> {
        let table = self
            .repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or_else(|| AppError::Validation(format!("table {} not found", table_uuid)))?;

        let safe_table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));
        let fields = self
            .repository
            .list_fields_by_table_uuid(table_uuid)
            .await?;
        let transaction = self.repository.db().begin().await?;
        delete_relation_multiple_links_for_fields(&transaction, &fields, None).await?;
        transaction
            .execute(Statement::from_string(
                DatabaseBackend::Postgres,
                format!("DELETE FROM {safe_table_name}"),
            ))
            .await
            .map_err(AppError::from)?;
        transaction.commit().await.map_err(AppError::from)?;

        Ok(())
    }

    pub async fn clear_field_values(
        &self,
        table_uuid: Uuid,
        field_uuid: Uuid,
    ) -> Result<(), AppError> {
        let table = self
            .repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or_else(|| AppError::Validation(format!("table {} not found", table_uuid)))?;
        let fields = self
            .repository
            .list_fields_by_table_uuid(table_uuid)
            .await?;
        let field = fields
            .iter()
            .find(|field| field.uuid == field_uuid)
            .ok_or_else(|| {
                AppError::Validation(format!(
                    "field {} not found in table {}",
                    field_uuid, table_uuid
                ))
            })?;

        let field_type = FieldType::from_str(&field.r#type)
            .map_err(|error| AppError::Validation(error.to_string()))?;
        if field.normalized_name == "id" || field_type == FieldType::Id {
            return Err(AppError::Validation(
                "the id field cannot be cleared".to_string(),
            ));
        }
        if field.is_required {
            return Err(AppError::Validation(format!(
                "required field '{}' cannot be cleared",
                field.name
            )));
        }

        let safe_table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));
        let safe_column_name = sanitize_sql_identifier(&field.normalized_name);
        let transaction = self.repository.db().begin().await?;
        transaction
            .execute(Statement::from_string(
                DatabaseBackend::Postgres,
                format!("UPDATE {safe_table_name} SET {safe_column_name} = NULL"),
            ))
            .await
            .map_err(AppError::from)?;
        if field_type == FieldType::RelationMultiple {
            delete_relation_multiple_links_for_fields(
                &transaction,
                std::slice::from_ref(field),
                None,
            )
            .await?;
        }
        transaction.commit().await.map_err(AppError::from)?;

        Ok(())
    }

    async fn load_relation_filter_contexts(
        &self,
        fields: &[custom_table_fields::Model],
        filter: &Value,
    ) -> Result<HashMap<Uuid, RelatedTableFilterContext>, AppError> {
        let relation_field_uuids = collect_nested_relation_filter_ids(fields, filter)?;
        let mut contexts = HashMap::with_capacity(relation_field_uuids.len());

        for relation_field_uuid in relation_field_uuids {
            let relation_field = fields
                .iter()
                .find(|field| field.uuid == relation_field_uuid)
                .ok_or_else(|| {
                    AppError::Validation(format!(
                        "relation field {} was not found in table filter metadata",
                        relation_field_uuid
                    ))
                })?;
            let related_table_uuid = relation_field
                .props
                .get("table_uuid")
                .and_then(Value::as_str)
                .and_then(|value| Uuid::parse_str(value).ok())
                .ok_or_else(|| {
                    AppError::Validation(format!(
                        "relation field '{}' has an invalid table_uuid",
                        relation_field.name
                    ))
                })?;
            let related_table = self
                .repository
                .find_table_by_uuid(related_table_uuid)
                .await?
                .ok_or_else(|| {
                    AppError::Validation(format!(
                        "related table {} for field '{}' was not found",
                        related_table_uuid, relation_field.name
                    ))
                })?;
            let allowed_field_ids = related_table
                .relation_filter_fields
                .as_ref()
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    AppError::Validation(format!(
                        "related table '{}' has no relation_filter_fields configured",
                        related_table.plural_name
                    ))
                })?
                .iter()
                .map(|value| {
                    value
                        .as_str()
                        .and_then(|value| Uuid::parse_str(value).ok())
                        .ok_or_else(|| {
                            AppError::Validation(format!(
                                "related table '{}' has an invalid relation_filter_fields entry",
                                related_table.plural_name
                            ))
                        })
                })
                .collect::<Result<HashSet<_>, _>>()?;
            let related_fields = self
                .repository
                .list_fields_by_table_uuid(related_table_uuid)
                .await?
                .into_iter()
                .filter(|field| allowed_field_ids.contains(&field.uuid))
                .collect();

            contexts.insert(
                relation_field_uuid,
                RelatedTableFilterContext {
                    table_name: sanitize_sql_identifier(&format!(
                        "custom_table_{}",
                        related_table.slug
                    )),
                    fields: related_fields,
                },
            );
        }

        Ok(contexts)
    }

    pub async fn get_record(
        &self,
        table_uuid: Uuid,
        record_id: String,
    ) -> Result<CustomTableRecordResponse, AppError> {
        self.get_record_on_connection(self.repository.db(), table_uuid, record_id)
            .await
    }

    async fn get_record_on_connection<C: ConnectionTrait + Sync>(
        &self,
        connection: &C,
        table_uuid: Uuid,
        record_id: String,
    ) -> Result<CustomTableRecordResponse, AppError> {
        let table = self
            .repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or_else(|| AppError::Validation(format!("table {} not found", table_uuid)))?;

        let fields = self.repository.list_fields_by_table_uuid(table_uuid).await?;
        let safe_table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));
        let select_columns = fields
            .iter()
            .map(|field| {
                let column_name = sanitize_sql_identifier(&field.normalized_name);
                format!("{column_name}::text AS \"{column_name}\"")
            })
            .collect::<Vec<_>>();
        let id_literal = parse_record_id(&record_id)?;
        let sql = format!(
            "SELECT {} FROM {safe_table_name} WHERE id = {id_literal} LIMIT 1",
            select_columns.join(", "),
        );

        let rows = connection
            .query_all(Statement::from_string(DatabaseBackend::Postgres, sql))
            .await
            .map_err(AppError::from)?;

        let row = rows
            .into_iter()
            .next()
            .ok_or_else(|| AppError::Validation(format!("record {} not found", record_id)))?;

        record_from_row(&fields, table_uuid, &row)
    }

    pub async fn create_record(
        &self,
        table_uuid: Uuid,
        payload: serde_json::Value,
    ) -> Result<CustomTableRecordResponse, AppError> {
        let transaction = self.repository.db().begin().await?;
        let record = self
            .create_record_in_transaction(table_uuid, payload, &transaction)
            .await?;
        transaction.commit().await.map_err(AppError::from)?;
        Ok(record)
    }

    async fn create_record_in_transaction(
        &self,
        table_uuid: Uuid,
        payload: serde_json::Value,
        transaction: &DatabaseTransaction,
    ) -> Result<CustomTableRecordResponse, AppError> {
        let table = self
            .repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or(AppError::Validation(format!("table {} not found", table_uuid)))?;

        let fields = self.repository.list_fields_by_table_uuid(table_uuid).await?;

        let table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));

        let mut payload_obj = payload
            .as_object()
            .cloned()
            .ok_or_else(|| AppError::Validation("record payload must be a JSON object".to_string()))?;

        for field in &fields {
            if field.normalized_name == "id" {
                payload_obj.remove("id");
                continue;
            }

            let field_type = FieldType::from_str(&field.r#type)
                .map_err(|err| AppError::Validation(err.to_string()))?;
            if field_type == FieldType::Id {
                continue;
            }

            let value = payload_obj
                .get(&field.normalized_name)
                .or_else(|| payload_obj.get(&field.name));
            let value = field_type
                .before_record_create(value, &field.props)
                .map_err(|err| AppError::Validation(err.to_string()))?;
            if let Some(value) = value {
                let value = if field_type == FieldType::RelationMultiple {
                    self.resolve_relation_multiple_value(
                        field,
                        &value,
                        transaction,
                        None,
                    )
                    .await?
                } else {
                    value
                };
                payload_obj.insert(field.normalized_name.clone(), value);
            }
        }

        validate_record_against_fields(&serde_json::Value::Object(payload_obj.clone()), &fields, true)?;

        let mut column_names = Vec::new();
        let mut value_literals = Vec::new();

        for field in &fields {
            let field_type = FieldType::from_str(&field.r#type)
                .map_err(|err| AppError::Validation(err.to_string()))?;
            if field_type == FieldType::Id {
                continue;
            }

            let key = field.normalized_name.clone();
            let value = payload_obj
                .get(&key)
                .or_else(|| payload_obj.get(&field.name));

            let Some(value) = value else {
                if field.is_required {
                    return Err(AppError::Validation(format!(
                        "missing required field '{}' for table record",
                        field.name
                    )));
                }
                continue;
            };
            column_names.push(sanitize_sql_identifier(&key));
            value_literals.push(sql_literal_for_field_value(field_type, value)?);
        }

        let insert_sql = if column_names.is_empty() {
            format!("INSERT INTO {table_name} DEFAULT VALUES RETURNING id::text AS \"id\"")
        } else {
            format!(
                "INSERT INTO {table_name} ({}) VALUES ({}) RETURNING id::text AS \"id\"",
                column_names.join(", "),
                value_literals.join(", ")
            )
        };

        let inserted_row = transaction
            .query_one(Statement::from_string(DatabaseBackend::Postgres, insert_sql))
            .await
            .map_err(AppError::from)?
            .ok_or_else(|| {
                AppError::Database(sea_orm::DbErr::Custom(
                    "insert query returned no record id".to_string(),
                ))
            })?;
        let record_id: String = inserted_row.try_get("", "id").map_err(AppError::from)?;
        let record_id = parse_record_id(&record_id)?;

        for field in &fields {
            if FieldType::from_str(&field.r#type)
                .map_err(|err| AppError::Validation(err.to_string()))?
                == FieldType::RelationMultiple
            {
                if let Some(value) = payload_obj
                    .get(&field.normalized_name)
                    .or_else(|| payload_obj.get(&field.name))
                {
                    replace_relation_multiple_links(transaction, field.uuid, record_id, value)
                        .await?;
                }
            }
        }
        let record = self
            .get_record_on_connection(transaction, table_uuid, record_id.to_string())
            .await?;
        for field in &fields {
            if field.normalized_name == "id" {
                continue;
            }
            let field_type = FieldType::from_str(&field.r#type)
                .map_err(|err| AppError::Validation(err.to_string()))?;
            field_type
                .after_record_create(
                    record.values.get(&field.normalized_name),
                    &field.props,
                )
                .map_err(|err| AppError::Validation(err.to_string()))?;
        }

        Ok(record)
    }

    async fn resolve_relation_multiple_value(
        &self,
        field: &custom_table_fields::Model,
        value: &Value,
        transaction: &DatabaseTransaction,
        linked_record_ids: Option<&HashSet<i64>>,
    ) -> Result<Value, AppError> {
        if value.is_null() {
            return Ok(Value::Null);
        }

        let entries = value.as_array().ok_or_else(|| {
            AppError::Validation(
                "relation_multiple value must be an array of IDs or record objects".to_string(),
            )
        })?;
        let related_table_uuid = field
            .props
            .get("table_uuid")
            .and_then(Value::as_str)
            .and_then(|value| Uuid::parse_str(value).ok())
            .ok_or_else(|| {
                AppError::Validation(format!(
                    "relation_multiple field '{}' has an invalid table_uuid",
                    field.name
                ))
            })?;
        let mut related_ids = Vec::with_capacity(entries.len());

        for entry in entries {
            if let Some(record_id) = entry.as_i64().filter(|id| *id > 0) {
                self.ensure_related_record_exists(
                    related_table_uuid,
                    record_id,
                    transaction,
                )
                .await?;
                related_ids.push(Value::from(record_id));
                continue;
            }

            let record_object = entry.as_object().ok_or_else(|| {
                AppError::Validation(
                    "relation_multiple entries must be positive IDs or record objects".to_string(),
                )
            })?;

            if let Some(record_id_value) = record_object.get("id") {
                let record_id = record_id_value
                    .as_i64()
                    .filter(|id| *id > 0)
                    .ok_or_else(|| {
                        AppError::Validation(
                            "relation_multiple object id must be a positive integer".to_string(),
                        )
                    })?;
                if !linked_record_ids.is_some_and(|ids| ids.contains(&record_id)) {
                    return Err(AppError::Validation(format!(
                        "record {} can only be updated through a relation_multiple field if it is already linked",
                        record_id
                    )));
                }

                let mut update_payload = record_object.clone();
                update_payload.remove("id");
                Box::pin(self.update_record_in_transaction(
                    related_table_uuid,
                    record_id.to_string(),
                    Value::Object(update_payload),
                    transaction,
                ))
                .await?;
                related_ids.push(Value::from(record_id));
            } else {
                let related_record = Box::pin(
                    self.create_record_in_transaction(
                        related_table_uuid,
                        Value::Object(record_object.clone()),
                        transaction,
                    ),
                )
                .await?;
                let related_id = related_record.id.as_i64().ok_or_else(|| {
                    AppError::Database(sea_orm::DbErr::Custom(
                        "created related record returned a non-numeric id".to_string(),
                    ))
                })?;
                related_ids.push(Value::from(related_id));
            }
        }

        Ok(Value::Array(related_ids))
    }

    async fn ensure_related_record_exists(
        &self,
        table_uuid: Uuid,
        record_id: i64,
        transaction: &DatabaseTransaction,
    ) -> Result<(), AppError> {
        let table = self
            .repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or_else(|| {
                AppError::Validation(format!("related table {} not found", table_uuid))
            })?;
        let table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));
        let row = transaction
            .query_one(Statement::from_string(
                DatabaseBackend::Postgres,
                format!("SELECT 1 FROM {table_name} WHERE id = {record_id} LIMIT 1"),
            ))
            .await
            .map_err(AppError::from)?;

        if row.is_none() {
            return Err(AppError::Validation(format!(
                "related record {} was not found in table '{}'",
                record_id, table.plural_name
            )));
        }

        Ok(())
    }

    pub async fn update_record(
        &self,
        table_uuid: Uuid,
        record_id: String,
        payload: serde_json::Value,
    ) -> Result<CustomTableRecordResponse, AppError> {
        let transaction = self.repository.db().begin().await?;
        let record = self
            .update_record_in_transaction(table_uuid, record_id, payload, &transaction)
            .await?;
        transaction.commit().await.map_err(AppError::from)?;
        Ok(record)
    }

    async fn update_record_in_transaction(
        &self,
        table_uuid: Uuid,
        record_id: String,
        payload: serde_json::Value,
        transaction: &DatabaseTransaction,
    ) -> Result<CustomTableRecordResponse, AppError> {
        let table = self
            .repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or(AppError::Validation(format!("table {} not found", table_uuid)))?;

        let fields = self.repository.list_fields_by_table_uuid(table_uuid).await?;
        let existing = self
            .get_record_on_connection(transaction, table_uuid, record_id.clone())
            .await?;
        let payload_obj = payload.as_object().ok_or_else(|| {
            AppError::Validation("record payload must be a JSON object".to_string())
        })?;
        let mut next_values = serde_json::Map::new();

        for field in &fields {
            if field.normalized_name == "id" {
                continue;
            }

            let field_type = FieldType::from_str(&field.r#type)
                .map_err(|err| AppError::Validation(err.to_string()))?;
            if field_type == FieldType::Id {
                continue;
            }

            let previous = existing.values.get(&field.normalized_name);
            let requested = payload_obj
                .get(&field.normalized_name)
                .or_else(|| payload_obj.get(&field.name));
            let next = field_type
                .before_record_update(previous, requested, &field.props)
                .map_err(|err| AppError::Validation(err.to_string()))?;

            if let Some(next) = next {
                let next = if field_type == FieldType::RelationMultiple {
                    let linked_record_ids = previous
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_i64)
                        .collect::<HashSet<_>>();
                    self.resolve_relation_multiple_value(
                        field,
                        &next,
                        transaction,
                        Some(&linked_record_ids),
                    )
                    .await?
                } else {
                    next
                };
                field_type
                    .validate_value(&next, &field.props)
                    .map_err(|err| AppError::Validation(err.to_string()))?;
                next_values.insert(field.normalized_name.clone(), next);
            }
        }

        validate_record_against_fields(&serde_json::Value::Object(next_values.clone()), &fields, false)?;

        if next_values.is_empty() {
            return Ok(existing);
        }

        let assignments = fields
            .iter()
            .filter_map(|field| {
                next_values
                    .get(&field.normalized_name)
                    .map(|value| (field, value))
            })
            .map(|(field, value)| {
                let field_type = FieldType::from_str(&field.r#type)
                    .map_err(|err| AppError::Validation(err.to_string()))?;
                let column = sanitize_sql_identifier(&field.normalized_name);
                Ok(format!(
                    "{column} = {}",
                    sql_literal_for_field_value(field_type, value)?
                ))
            })
            .collect::<Result<Vec<_>, AppError>>()?;
        let table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));
        let id_literal = parse_record_id(&record_id)?;
        let sql = format!(
            "UPDATE {table_name} SET {} WHERE id = {id_literal}",
            assignments.join(", ")
        );

        transaction
            .execute(Statement::from_string(DatabaseBackend::Postgres, sql))
            .await
            .map_err(AppError::from)?;
        let source_record_id = parse_record_id(&record_id)?;
        for field in &fields {
            if let Some(value) = next_values.get(&field.normalized_name) {
                if FieldType::from_str(&field.r#type)
                    .map_err(|err| AppError::Validation(err.to_string()))?
                    == FieldType::RelationMultiple
                {
                    replace_relation_multiple_links(
                        transaction,
                        field.uuid,
                        source_record_id,
                        value,
                    )
                    .await?;
                }
            }
        }
        let updated = self
            .get_record_on_connection(transaction, table_uuid, record_id)
            .await?;
        for field in &fields {
            let Some(next) = next_values.get(&field.normalized_name) else {
                continue;
            };
            let field_type = FieldType::from_str(&field.r#type)
                .map_err(|err| AppError::Validation(err.to_string()))?;
            field_type
                .after_record_update(
                    existing.values.get(&field.normalized_name),
                    updated.values.get(&field.normalized_name).or(Some(next)),
                    &field.props,
                )
                .map_err(|err| AppError::Validation(err.to_string()))?;
        }

        Ok(updated)
    }

    pub async fn delete_record(&self, table_uuid: Uuid, record_id: String) -> Result<(), AppError> {
        let table = self
            .repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or_else(|| AppError::Validation(format!("table {} not found", table_uuid)))?;

        let fields = self.repository.list_fields_by_table_uuid(table_uuid).await?;
        let record = self.get_record(table_uuid, record_id.clone()).await?;
        for field in &fields {
            if field.normalized_name == "id" {
                continue;
            }
            let field_type = FieldType::from_str(&field.r#type)
                .map_err(|err| AppError::Validation(err.to_string()))?;
            field_type
                .before_record_delete(
                    record.values.get(&field.normalized_name),
                    &field.props,
                )
                .map_err(|err| AppError::Validation(err.to_string()))?;
        }

        let id_literal = parse_record_id(&record_id)?;
        let safe_table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));
        let sql = format!("DELETE FROM {safe_table_name} WHERE id = {id_literal}");

        let transaction = self.repository.db().begin().await?;
        delete_relation_multiple_links_for_fields(
            &transaction,
            &fields,
            Some(parse_record_id(&record_id)?),
        )
        .await?;
        transaction
            .execute(Statement::from_string(DatabaseBackend::Postgres, sql))
            .await
            .map_err(AppError::from)?;
        transaction.commit().await.map_err(AppError::from)?;

        for field in &fields {
            if field.normalized_name == "id" {
                continue;
            }
            let field_type = FieldType::from_str(&field.r#type)
                .map_err(|err| AppError::Validation(err.to_string()))?;
            field_type
                .after_record_delete(
                    record.values.get(&field.normalized_name),
                    &field.props,
                )
                .map_err(|err| AppError::Validation(err.to_string()))?;
        }

        Ok(())
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct CustomTableRecordResponse {
    pub id: Value,
    pub table_uuid: Uuid,
    pub values: serde_json::Value,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct CustomTableRecordsResponse {
    pub records: Vec<CustomTableRecordResponse>,
    pub total: i64,
}

struct RelatedTableFilterContext {
    table_name: String,
    fields: Vec<custom_table_fields::Model>,
}

fn normalize_filter_expression(filter: &Value) -> &Value {
    if let Some(inner) = filter.get("$filters") {
        return inner;
    }
    filter
}

fn build_sql_filter_expression(
    fields: &[custom_table_fields::Model],
    filter: &Value,
    relation_contexts: &HashMap<Uuid, RelatedTableFilterContext>,
    table_name: &str,
) -> Result<String, AppError> {
    let filter = normalize_filter_expression(filter);
    let object = filter.as_object().ok_or_else(|| {
        AppError::Validation("filter must be a JSON object".to_string())
    })?;

    if let Some(and_filters) = object.get("$and") {
        let filters = and_filters
            .as_array()
            .ok_or_else(|| AppError::Validation("$and must be an array".to_string()))?;
        let clauses = filters
            .iter()
            .map(|child| {
                build_sql_filter_expression(fields, child, relation_contexts, table_name)
            })
            .collect::<Result<Vec<_>, _>>()?;
        return Ok(format!("({})", clauses.join(" AND ")));
    }

    if let Some(or_filters) = object.get("$or") {
        let filters = or_filters
            .as_array()
            .ok_or_else(|| AppError::Validation("$or must be an array".to_string()))?;
        let clauses = filters
            .iter()
            .map(|child| {
                build_sql_filter_expression(fields, child, relation_contexts, table_name)
            })
            .collect::<Result<Vec<_>, _>>()?;
        return Ok(format!("({})", clauses.join(" OR ")));
    }

    if let Some(not_filter) = object.get("$not") {
        let clause =
            build_sql_filter_expression(fields, not_filter, relation_contexts, table_name)?;
        return Ok(format!("NOT ({clause})"));
    }

    let mut clauses = Vec::new();

    for (field_key, raw_condition) in object {
        if field_key.starts_with('$') {
            continue;
        }

        let field_key = validate_field_name(field_key)
            .map_err(|err| AppError::Validation(err.to_string()))?;

        let field = find_field_by_key(fields, &field_key)?;

        let field_type = FieldType::from_str(&field.r#type)
            .map_err(|err| AppError::Validation(err.to_string()))?;

        if matches!(
            field_type,
            FieldType::Relation | FieldType::RelationMultiple
        ) && raw_condition.is_object()
            && !is_relation_operator_object(raw_condition)
        {
            let context = relation_contexts.get(&field.uuid).ok_or_else(|| {
                AppError::Validation(format!(
                    "related-field filters are not available for relation '{}'",
                    field.name
                ))
            })?;
            let related_filter = build_sql_filter_expression(
                &context.fields,
                raw_condition,
                &HashMap::new(),
                &context.table_name,
            )?;
            let relation_sql = if field_type == FieldType::Relation {
                let source_column = sanitize_sql_identifier(&field.normalized_name);
                format!(
                    "EXISTS (SELECT 1 FROM {} AS related_record \
                     WHERE related_record.id::BIGINT = {table_name}.{source_column} \
                     AND {related_filter})",
                    context.table_name
                )
            } else {
                format!(
                    "EXISTS (SELECT 1 FROM relation_multiple_values AS relation_link \
                     JOIN {} AS related_record \
                       ON related_record.id::BIGINT = relation_link.related_record_id \
                     WHERE relation_link.field_uuid = '{}' \
                       AND relation_link.source_record_id = {table_name}.id::BIGINT \
                       AND {related_filter})",
                    context.table_name, field.uuid
                )
            };
            clauses.push(relation_sql);
            continue;
        }

        let definition = resolve_field_definition(field_type.as_str())
            .map_err(|err| AppError::Validation(err.to_string()))?;

        let clause = if raw_condition.is_object() {
            let operators = raw_condition.as_object().ok_or_else(|| {
                AppError::Validation(format!("filter for '{}' must be an object", field_key))
            })?;

            let sub_clauses = operators
                .iter()
                .map(|(operator_name, expected_value)| {
                    let normalized_operator =
                        operator_name.strip_prefix('$').unwrap_or(operator_name);
                    let operator = FieldFilterOperator::from_str(normalized_operator)
                        .map_err(|err| AppError::Validation(err.to_string()))?;
                    if field_type == FieldType::RelationMultiple {
                        return build_relation_multiple_sql_filter(
                            field,
                            table_name,
                            operator,
                            expected_value,
                        );
                    }
                    definition
                        .build_sql_filter(&field.normalized_name, operator, expected_value)
                        .map_err(|err| AppError::Validation(err.to_string()))
                })
                .collect::<Result<Vec<_>, AppError>>()?;
            format!("({})", sub_clauses.join(" AND "))
        } else {
            if field_type == FieldType::RelationMultiple {
                return Err(AppError::Validation(
                    "relation_multiple filters require contains or in".to_string(),
                ));
            }
            definition
                .build_sql_filter(&field.normalized_name, FieldFilterOperator::Eq, raw_condition)
                .map_err(|err| AppError::Validation(err.to_string()))?
        };

        clauses.push(clause);
    }

    Ok(if clauses.is_empty() {
        "TRUE".to_string()
    } else {
        format!("({})", clauses.join(" AND "))
    })
}

fn find_field_by_key<'a>(
    fields: &'a [custom_table_fields::Model],
    field_key: &str,
) -> Result<&'a custom_table_fields::Model, AppError> {
    let field_key = validate_field_name(field_key)
        .map_err(|error| AppError::Validation(error.to_string()))?;

    fields
        .iter()
        .find(|field| {
            field.uuid.to_string() == field_key
                || field.name == field_key
                || field.normalized_name == field_key
        })
        .ok_or_else(|| AppError::Validation(format!("field '{}' not found in table", field_key)))
}

fn is_relation_operator_object(condition: &Value) -> bool {
    condition.as_object().is_some_and(|operators| {
        !operators.is_empty()
            && operators.keys().all(|key| {
                FieldFilterOperator::from_str(key.strip_prefix('$').unwrap_or(key)).is_ok()
            })
    })
}

fn collect_nested_relation_filter_ids(
    fields: &[custom_table_fields::Model],
    filter: &Value,
) -> Result<HashSet<Uuid>, AppError> {
    let filter = normalize_filter_expression(filter);
    let object = filter.as_object().ok_or_else(|| {
        AppError::Validation("filter must be a JSON object".to_string())
    })?;
    let mut relation_ids = HashSet::new();

    for logical_operator in ["$and", "$or"] {
        if let Some(filters) = object.get(logical_operator) {
            let filters = filters.as_array().ok_or_else(|| {
                AppError::Validation(format!("{logical_operator} must be an array"))
            })?;
            for child in filters {
                relation_ids.extend(collect_nested_relation_filter_ids(fields, child)?);
            }
            return Ok(relation_ids);
        }
    }

    if let Some(not_filter) = object.get("$not") {
        return collect_nested_relation_filter_ids(fields, not_filter);
    }

    for (field_key, condition) in object {
        if field_key.starts_with('$') {
            continue;
        }
        let field = find_field_by_key(fields, field_key)?;
        let field_type = FieldType::from_str(&field.r#type)
            .map_err(|error| AppError::Validation(error.to_string()))?;
        if matches!(
            field_type,
            FieldType::Relation | FieldType::RelationMultiple
        ) && condition.is_object()
            && !is_relation_operator_object(condition)
        {
            relation_ids.insert(field.uuid);
        }
    }

    Ok(relation_ids)
}

fn build_relation_multiple_sql_filter(
    field: &custom_table_fields::Model,
    table_name: &str,
    operator: FieldFilterOperator,
    expected: &Value,
) -> Result<String, AppError> {
    let field_uuid = field.uuid;
    let link_table = "relation_multiple_values";
    let condition = match operator {
        FieldFilterOperator::Contains => {
            let id = expected.as_i64().filter(|id| *id > 0).ok_or_else(|| {
                AppError::Validation("contains requires a positive record ID".to_string())
            })?;
            format!("relation_link.related_record_id = {id}")
        }
        FieldFilterOperator::In => {
            let ids = expected
                .as_array()
                .ok_or_else(|| AppError::Validation("in filter requires an array".to_string()))?
                .iter()
                .map(|value| {
                    value.as_i64().filter(|id| *id > 0).ok_or_else(|| {
                        AppError::Validation(
                            "in filter values must be positive integers".to_string(),
                        )
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            if ids.is_empty() {
                return Ok("FALSE".to_string());
            }
            format!(
                "relation_link.related_record_id IN ({})",
                ids.iter()
                    .map(i64::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
        _ => {
            return Err(AppError::Validation(format!(
                "operator {} is not supported for relation_multiple filters",
                operator.as_str()
            )))
        }
    };

    Ok(format!(
        "EXISTS (SELECT 1 FROM {link_table} AS relation_link \
         WHERE relation_link.field_uuid = '{field_uuid}' \
           AND relation_link.source_record_id = {table_name}.id::BIGINT \
           AND {condition})"
    ))
}

fn validate_allowed_field_key(value: &str) -> Result<String, AppError> {
    validate_field_name(value)
        .map_err(|err| AppError::Validation(err.to_string()))
}

async fn replace_relation_multiple_links<C: ConnectionTrait + Sync>(
    connection: &C,
    field_uuid: Uuid,
    source_record_id: i64,
    value: &Value,
) -> Result<(), AppError> {
    let delete_sql = format!(
        "DELETE FROM relation_multiple_values \
         WHERE field_uuid = '{field_uuid}' AND source_record_id = {source_record_id}"
    );
    connection
        .execute(Statement::from_string(
            DatabaseBackend::Postgres,
            delete_sql,
        ))
        .await
        .map_err(AppError::from)?;

    let Some(related_ids) = value.as_array() else {
        if value.is_null() {
            return Ok(());
        }
        return Err(AppError::Validation(
            "relation_multiple value must be an array or null".to_string(),
        ));
    };
    if related_ids.is_empty() {
        return Ok(());
    }

    let values = related_ids
        .iter()
        .enumerate()
        .map(|(position, value)| {
            let related_id = value.as_i64().filter(|id| *id > 0).ok_or_else(|| {
                AppError::Validation(
                    "relation_multiple values must be positive integers".to_string(),
                )
            })?;
            let position = i32::try_from(position).map_err(|_| {
                AppError::Validation("too many relation_multiple values".to_string())
            })?;
            Ok(format!(
                "('{field_uuid}', {source_record_id}, {related_id}, {position})"
            ))
        })
        .collect::<Result<Vec<_>, AppError>>()?;
    let insert_sql = format!(
        "INSERT INTO relation_multiple_values \
         (field_uuid, source_record_id, related_record_id, position) VALUES {}",
        values.join(", ")
    );
    connection
        .execute(Statement::from_string(
            DatabaseBackend::Postgres,
            insert_sql,
        ))
        .await
        .map_err(AppError::from)?;

    Ok(())
}

async fn delete_relation_multiple_links_for_fields<C: ConnectionTrait + Sync>(
    connection: &C,
    fields: &[custom_table_fields::Model],
    source_record_id: Option<i64>,
) -> Result<(), AppError> {
    let mut relation_field_ids = Vec::new();
    for field in fields {
        let field_type = FieldType::from_str(&field.r#type)
            .map_err(|error| AppError::Validation(error.to_string()))?;
        if field_type == FieldType::RelationMultiple {
            relation_field_ids.push(format!("'{}'", field.uuid));
        }
    }
    if relation_field_ids.is_empty() {
        return Ok(());
    }

    let source_clause = source_record_id
        .map(|id| format!(" AND source_record_id = {id}"))
        .unwrap_or_default();
    let sql = format!(
        "DELETE FROM relation_multiple_values \
         WHERE field_uuid IN ({}){source_clause}",
        relation_field_ids.join(", ")
    );
    connection
        .execute(Statement::from_string(DatabaseBackend::Postgres, sql))
        .await
        .map_err(AppError::from)?;

    Ok(())
}

fn parse_record_id(record_id: &str) -> Result<i64, AppError> {
    record_id
        .parse::<i64>()
        .ok()
        .filter(|id| *id > 0)
        .ok_or_else(|| AppError::Validation("record id must be a positive integer".to_string()))
}

fn parse_sql_value_for_field(field: &custom_table_fields::Model, raw: &str) -> Value {
    let field_type = FieldType::from_str(&field.r#type).unwrap_or(FieldType::Text);

    match field_type {
        FieldType::Boolean => raw
            .parse::<bool>()
            .map(serde_json::Value::Bool)
            .unwrap_or(serde_json::Value::Null),
        FieldType::Number | FieldType::Decimal => raw
            .parse::<f64>()
            .map(|value| {
                let number = if value.fract() == 0.0 && value >= i64::MIN as f64 && value <= i64::MAX as f64 {
                    serde_json::Number::from(value as i64)
                } else {
                    serde_json::Number::from_f64(value).unwrap_or(serde_json::Number::from(0))
                };
                serde_json::Value::Number(number)
            })
            .unwrap_or(serde_json::Value::Null),
        FieldType::Id => raw
            .parse::<i64>()
            .map(serde_json::Number::from)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        FieldType::Date | FieldType::DateTime | FieldType::Text | FieldType::Select
        | FieldType::Uuid => Value::String(raw.to_string()),
        FieldType::Relation => raw
            .parse::<i64>()
            .map(serde_json::Number::from)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        FieldType::MultiSelect | FieldType::Json | FieldType::RelationMultiple => {
            serde_json::from_str(raw).unwrap_or(Value::Null)
        }
    }
}

fn escape_sql_string(value: &str) -> String {
    value.replace("'", "''")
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

fn sql_literal_for_value(value: &Value) -> Result<String, AppError> {
    match value {
        Value::Null => Ok("NULL".to_string()),
        Value::Bool(v) => Ok(v.to_string()),
        Value::Number(v) => Ok(v.to_string()),
        Value::String(v) => Ok(format!("'{}'", escape_sql_string(v))),
        Value::Array(values) => {
            let items = values
                .iter()
                .map(sql_literal_for_value)
                .collect::<Result<Vec<_>, _>>()?;
            Ok(format!("({})", items.join(", ")))
        }
        Value::Object(_) => Err(AppError::Validation(
            "JSON objects are not supported in filter literals".to_string(),
        )),
    }
}

fn sql_literal_for_field_value(field_type: FieldType, value: &Value) -> Result<String, AppError> {
    if value.is_null() {
        return Ok("NULL".to_string());
    }

    if matches!(
        field_type,
        FieldType::Json | FieldType::MultiSelect | FieldType::RelationMultiple
    ) {
        let json = serde_json::to_string(value)
            .map_err(|err| AppError::Validation(format!("could not serialize JSON field: {err}")))?;
        return Ok(format!("'{}'::JSONB", escape_sql_string(&json)));
    }

    sql_literal_for_value(value)
}

fn validate_record_against_fields(
    payload: &serde_json::Value,
    fields: &[custom_table_fields::Model],
    require_all_fields: bool,
) -> Result<(), AppError> {
    let obj = payload.as_object().ok_or_else(|| {
        AppError::Validation("record payload must be a JSON object".to_string())
    })?;

    for field in fields {
        let name = field.normalized_name.clone();
        let field_type = FieldType::from_str(&field.r#type)
            .map_err(|err| AppError::Validation(err.to_string()))?;
        if field.normalized_name == "id" || field_type == FieldType::Id {
            continue;
        }

        let value = obj.get(&name).or_else(|| obj.get(&field.name));

        if let Some(value) = value {
            if field.is_required && value.is_null() {
                return Err(AppError::Validation(format!(
                    "field '{}' cannot be null",
                    field.name
                )));
            }
            let props = field.props.clone();
            field_type
                .validate_value(value, &props)
                .map_err(|err| AppError::Validation(err.to_string()))?;
        } else if field.is_required && require_all_fields {
            return Err(AppError::Validation(format!(
                "missing required field '{}' for table record",
                field.name
            )));
        }
    }

    Ok(())
}

fn record_from_row(
    fields: &[custom_table_fields::Model],
    table_uuid: Uuid,
    row: &sea_orm::QueryResult,
) -> Result<CustomTableRecordResponse, AppError> {
    let mut object = serde_json::Map::new();

    for field in fields {
        let column_name = sanitize_sql_identifier(&field.normalized_name);
        let raw: Option<String> = row.try_get("", &column_name).map_err(AppError::from)?;
        let value = raw
            .map(|raw| parse_sql_value_for_field(&field, &raw))
            .unwrap_or(serde_json::Value::Null);

        object.insert(field.normalized_name.clone(), value);
    }

    let id = object.get("id").cloned().ok_or_else(|| {
        AppError::Database(sea_orm::DbErr::Custom(
            "record query returned no id column".to_string(),
        ))
    })?;

    Ok(CustomTableRecordResponse {
        id,
        table_uuid,
        values: serde_json::Value::Object(object),
    })
}
