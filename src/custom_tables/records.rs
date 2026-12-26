use std::{
    collections::{HashMap, HashSet},
    str::FromStr,
};

use sea_orm::{
    ConnectionTrait, DatabaseBackend, DatabaseTransaction, EntityTrait, Statement, TransactionTrait,
};
use serde_json::Value;
use uuid::Uuid;

use crate::{
    custom_tables::{
        field_type::{validate_field_name, FieldFilterOperator, FieldType},
        field_types::resolve_field_definition,
        repository::CustomTableRepository,
    },
    entities::{constants, custom_table_fields},
    error::AppError,
    database::query_statistics::{QueryMeasurement, QueryStatisticsService},
};

#[derive(Clone)]
pub struct CustomTableRecordService<R> {
    repository: R,
    query_statistics: QueryStatisticsService,
}

impl<R> CustomTableRecordService<R>
where
    R: CustomTableRepository,
{
    pub fn new(repository: R, query_statistics: QueryStatisticsService) -> Self {
        Self {
            repository,
            query_statistics,
        }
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
        let mut measurement = self.query_statistics.start();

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

            collect_query_filter_statistics(
                table_uuid,
                &fields,
                filter_expr,
                &relation_contexts,
                &mut measurement,
            )?;

            // Remplace les références constant:UUID par leurs vraies valeurs.
            let resolved_filter = self
                .resolve_filter_bindings(&fields, filter_expr, &relation_contexts)
                .await?;

            Some(build_sql_filter_expression(
                &fields,
                &resolved_filter,
                &relation_contexts,
                &safe_table_name,
                0,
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
                    .transpose()?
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

        self.query_statistics
            .end(measurement, records.len() as u64)
            .await
            .map_err(AppError::from)?;

        Ok(CustomTableRecordsResponse { records, total })
    }

    /// Parcourt les lignes d'une recherche de dashboard avec un curseur PostgreSQL.
    /// Une seule ligne et les seules colonnes utiles sont gardées en mémoire à la fois.
    pub async fn for_each_dashboard_record<F>(
        &self,
        table_uuid: Uuid,
        filters: Option<Value>,
        date_field_uuid: Uuid,
        value_field_uuids: &[Uuid],
        frequency: &str,
        group_by_period: bool,
        mut visit: F,
    ) -> Result<i64, AppError>
    where
        F: FnMut(Option<String>, HashMap<Uuid, Value>) -> Result<(), AppError>,
    {
        let table = self.repository.find_table_by_uuid(table_uuid).await?
            .ok_or_else(|| AppError::Validation(format!("table {table_uuid} not found")))?;
        let fields = self.repository.list_fields_by_table_uuid(table_uuid).await?;
        let date_field = fields.iter().find(|field| field.uuid == date_field_uuid)
            .ok_or_else(|| AppError::Validation(format!("date field {date_field_uuid} not found")))?;
        if !matches!(date_field.r#type.as_str(), "date" | "date_time" | "created_at" | "updated_at") {
            return Err(AppError::Validation("dashboard date field must be a date or datetime field".into()));
        }

        let mut selected_fields = Vec::new();
        for field_uuid in value_field_uuids {
            if selected_fields.iter().any(|field: &custom_table_fields::Model| field.uuid == *field_uuid) {
                continue;
            }
            let field = fields.iter().find(|field| field.uuid == *field_uuid)
                .ok_or_else(|| AppError::Validation(format!("calculation field {field_uuid} not found")))?;
            if !matches!(field.r#type.as_str(), "number" | "decimal" | "calculation" | "id") {
                return Err(AppError::Validation(format!(
                    "dashboard calculation field '{}' must be numeric", field.name
                )));
            }
            selected_fields.push(field.clone());
        }

        let safe_table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));
        let relation_contexts = if let Some(filter) = &filters {
            self.load_relation_filter_contexts(&fields, filter).await?
        } else {
            HashMap::new()
        };
        let where_clause = if let Some(filter) = &filters {
            let resolved = self.resolve_filter_bindings(&fields, filter, &relation_contexts).await?;
            Some(build_sql_filter_expression(
                &fields, &resolved, &relation_contexts, &safe_table_name, 0,
            )?)
        } else {
            None
        };

        let date_column = sanitize_sql_identifier(&date_field.normalized_name);
        let period_expression = if !group_by_period {
            "'global'::text".to_string()
        } else {
            let truncation = match frequency {
                "day" => "day",
                "month" => "month",
                "year" => "year",
                other => return Err(AppError::Validation(format!("unsupported dashboard frequency '{other}'"))),
            };
            let format = match frequency {
                "day" => "YYYY-MM-DD",
                "month" => "YYYY-MM",
                "year" => "YYYY",
                _ => unreachable!(),
            };
            format!(
                "COALESCE(to_char(date_trunc('{truncation}', {date_column}::timestamp), '{format}'), 'undated')"
            )
        };

        let mut columns = vec![format!("{period_expression} AS \"__period\"")];
        for field in &selected_fields {
            let column = sanitize_sql_identifier(&field.normalized_name);
            columns.push(format!("{column}::text AS \"value_{}\"", field.uuid));
        }
        let mut sql = format!("SELECT {} FROM {safe_table_name}", columns.join(", "));
        if let Some(where_clause) = where_clause {
            sql.push_str(&format!(" WHERE {where_clause}"));
        }
        sql.push_str(" ORDER BY id::BIGINT ASC");

        let transaction = self.repository.db().begin().await?;
        let cursor_name = format!("dashboard_cursor_{}", Uuid::new_v4().simple());
        let result: Result<i64, AppError> = async {
            transaction.execute(Statement::from_string(
                DatabaseBackend::Postgres,
                format!("DECLARE {cursor_name} NO SCROLL CURSOR FOR {sql}"),
            )).await.map_err(AppError::from)?;

            let mut processed = 0_i64;
            loop {
                let Some(row) = transaction.query_one(Statement::from_string(
                    DatabaseBackend::Postgres,
                    format!("FETCH FORWARD 1 FROM {cursor_name}"),
                )).await.map_err(AppError::from)? else {
                    break;
                };

                let period: Option<String> = row.try_get("", "__period").map_err(AppError::from)?;
                let mut values = HashMap::with_capacity(selected_fields.len());
                for field in &selected_fields {
                    let alias = format!("value_{}", field.uuid);
                    let raw: Option<String> = row.try_get("", &alias).map_err(AppError::from)?;
                    let value = raw
                        .map(|raw| parse_sql_value_for_field(field, &raw))
                        .transpose()?
                        .unwrap_or(Value::Null);
                    values.insert(field.uuid, value);
                }

                visit(period, values)?;
                processed += 1;
            }

            transaction.execute(Statement::from_string(
                DatabaseBackend::Postgres,
                format!("CLOSE {cursor_name}"),
            )).await.map_err(AppError::from)?;

            Ok(processed)
        }.await;

        match result {
            Ok(processed) => {
                transaction.commit().await.map_err(AppError::from)?;
                Ok(processed)
            }
            Err(error) => {
                transaction.rollback().await.map_err(AppError::from)?;
                Err(error)
            }
        }
    }

    async fn resolve_filter_bindings(
        &self,
        fields: &[custom_table_fields::Model],
        filter: &Value,
        relation_contexts: &HashMap<Uuid, RelatedTableFilterContext>,
    ) -> Result<Value, AppError> {
        let filter = normalize_filter_expression(filter);

        let object = filter
            .as_object()
            .ok_or_else(|| AppError::Validation("filter must be a JSON object".to_string()))?;

        let mut resolved = serde_json::Map::new();

        for (key, condition) in object {
            // Opérateurs logiques
            if key == "$and" || key == "$or" {
                let children = condition
                    .as_array()
                    .ok_or_else(|| AppError::Validation(format!("{key} must be an array")))?;

                let mut resolved_children = Vec::with_capacity(children.len());

                for child in children {
                    resolved_children.push(
                        Box::pin(self.resolve_filter_bindings(fields, child, relation_contexts))
                            .await?,
                    );
                }

                resolved.insert(key.clone(), Value::Array(resolved_children));
                continue;
            }

            if key == "$not" {
                resolved.insert(
                    key.clone(),
                    Box::pin(self.resolve_filter_bindings(fields, condition, relation_contexts))
                        .await?,
                );
                continue;
            }

            if key.starts_with('$') {
                resolved.insert(key.clone(), condition.clone());
                continue;
            }

            let is_binding = key.starts_with("bind:");

            let field_key = key.strip_prefix("bind:").unwrap_or(key);

            let field = find_field_by_key(fields, field_key)?;

            // Binding : on résout chaque valeur de comparaison.
            if is_binding {
                let resolved_condition = if let Some(operators) = condition.as_object() {
                    let mut resolved_operators = serde_json::Map::new();

                    for (operator, expected_value) in operators {
                        let value = self.resolve_bindable_value(field, expected_value).await?;

                        resolved_operators.insert(operator.clone(), value);
                    }

                    Value::Object(resolved_operators)
                } else {
                    self.resolve_bindable_value(field, condition).await?
                };

                resolved.insert(field.normalized_name.clone(), resolved_condition);

                continue;
            }

            // Relation imbriquée : on résout aussi ses éventuels bindings.
            if let Some(context) = relation_contexts.get(&field.uuid) {
                if condition.is_object() && !is_relation_operator_object(condition) {
                    let nested = Box::pin(self.resolve_filter_bindings(
                        &context.fields,
                        condition,
                        relation_contexts,
                    ))
                    .await?;

                    resolved.insert(key.clone(), nested);
                    continue;
                }
            }

            resolved.insert(key.clone(), condition.clone());
        }

        Ok(Value::Object(resolved))
    }

    async fn resolve_bindable_value(
        &self,
        field: &custom_table_fields::Model,
        value: &Value,
    ) -> Result<Value, AppError> {
        let binding = value.as_str().ok_or_else(|| {
            AppError::Validation(format!(
                "binding for field '{}' must be a string",
                field.name
            ))
        })?;

        let (bind_type, uuid_string) = binding
            .split_once(':')
            .ok_or_else(|| AppError::Validation(format!("invalid binding: {binding}")))?;

        match bind_type {
            "constant" => {
                let uuid = Uuid::parse_str(uuid_string).map_err(|_| {
                    AppError::Validation(format!("invalid constant UUID: {uuid_string}"))
                })?;

                let constant = constants::Entity::find_by_id(uuid)
                    .one(self.repository.db())
                    .await
                    .map_err(AppError::from)?
                    .ok_or_else(|| {
                        AppError::Validation(format!("constant '{}' not found", uuid))
                    })?;

                // Vérification des types autorisés par la configuration du champ.
                let allowed_types = field.props.get("bindableTypes").and_then(Value::as_array);

                let compatible = match allowed_types {
                    Some(types) => types
                        .iter()
                        .any(|allowed| allowed.as_str() == Some(constant.field_type.as_str())),
                    None => constant.field_type == field.r#type,
                };

                if !compatible {
                    return Err(AppError::Validation(format!(
                        "constant '{}' has incompatible type '{}' for field '{}'",
                        constant.name, constant.field_type, field.name
                    )));
                }

                constant.value.ok_or_else(|| {
                    AppError::Validation(format!("constant '{}' has no value", constant.name))
                })
            }

            other => Err(AppError::Validation(format!(
                "unsupported binding type '{}'",
                other
            ))),
        }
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
        let mut contexts = HashMap::new();

        self.load_relation_filter_contexts_recursive(fields, filter, &mut contexts, 0)
            .await?;

        Ok(contexts)
    }

    async fn load_relation_filter_contexts_recursive<'a>(
        &'a self,
        fields: &'a [custom_table_fields::Model],
        filter: &'a Value,
        contexts: &'a mut HashMap<Uuid, RelatedTableFilterContext>,
        depth: usize,
    ) -> Result<(), AppError> {
        Box::pin(async move {
            let filter = normalize_filter_expression(filter);

            let object = filter
                .as_object()
                .ok_or_else(|| AppError::Validation("filter must be a JSON object".to_string()))?;

            // Les opérateurs logiques ne représentent pas une profondeur
            // supplémentaire : on parcourt simplement leurs enfants.
            for logical_operator in ["$and", "$or"] {
                if let Some(filters) = object.get(logical_operator) {
                    let filters = filters.as_array().ok_or_else(|| {
                        AppError::Validation(format!("{logical_operator} must be an array"))
                    })?;

                    for child in filters {
                        self.load_relation_filter_contexts_recursive(
                            fields, child, contexts, depth,
                        )
                        .await?;
                    }

                    return Ok(());
                }
            }

            if let Some(not_filter) = object.get("$not") {
                self.load_relation_filter_contexts_recursive(fields, not_filter, contexts, depth)
                    .await?;

                return Ok(());
            }

            for (field_key, condition) in object {
                if field_key.starts_with('$') {
                    continue;
                }

                let field = find_field_by_key(fields, field_key)?;

                let field_type = FieldType::from_str(&field.r#type)
                    .map_err(|error| AppError::Validation(error.to_string()))?;

                // On ignore les relations utilisées avec leurs opérateurs
                // classiques (contains, in, etc.).
                if !matches!(
                    field_type,
                    FieldType::Relation | FieldType::RelationMultiple
                ) || !condition.is_object()
                    || is_relation_operator_object(condition)
                {
                    continue;
                }

                // Protection contre les filtres trop profondément imbriqués.
                if depth >= MAX_RELATION_FILTER_DEPTH {
                    return Err(AppError::Validation(format!(
                        "relation filter exceeds maximum depth of {} at relation '{}'",
                        MAX_RELATION_FILTER_DEPTH, field.name
                    )));
                }

                let related_table_uuid = field
                    .props
                    .get("table_uuid")
                    .and_then(Value::as_str)
                    .and_then(|value| Uuid::parse_str(value).ok())
                    .ok_or_else(|| {
                        AppError::Validation(format!(
                            "relation field '{}' has an invalid table_uuid",
                            field.name
                        ))
                    })?;

                let related_table = self
                    .repository
                    .find_table_by_uuid(related_table_uuid)
                    .await?
                    .ok_or_else(|| {
                        AppError::Validation(format!(
                            "related table {} for field '{}' was not found",
                            related_table_uuid, field.name
                        ))
                    })?;

                let related_fields = self
                    .repository
                    .list_fields_by_table_uuid(related_table_uuid)
                    .await?;

                let related_table_name =
                    sanitize_sql_identifier(&format!("custom_table_{}", related_table.slug));

                // On enrichit le contexte existant.
                contexts.insert(
                    field.uuid,
                    RelatedTableFilterContext {
                        table_name: related_table_name,
                        fields: related_fields.clone(),
                    },
                );

                // On descend dans la relation en réutilisant le contexte.
                self.load_relation_filter_contexts_recursive(
                    &related_fields,
                    condition,
                    contexts,
                    depth + 1,
                )
                .await?;
            }

            Ok(())
        })
        .await
    }

    /// Looks up a record by its id without treating a missing record as an error.
    pub async fn find_record(
        &self,
        table_uuid: Uuid,
        record_id: &str,
    ) -> Result<Option<CustomTableRecordResponse>, AppError> {
        let result = self.list_records_by_table(
            table_uuid,
            Some(serde_json::json!({ "id": record_id })),
            Some(0),
            Some(1),
        ).await?;
        Ok(result.records.into_iter().next())
    }

    pub async fn find_record_in_transaction(
        &self,
        table_uuid: Uuid,
        record_id: &str,
        transaction: &DatabaseTransaction,
    ) -> Result<Option<CustomTableRecordResponse>, AppError> {
        let table = self.repository.find_table_by_uuid_in_tx(transaction, table_uuid).await?
            .ok_or(AppError::Validation(format!("table {} not found", table_uuid)))?;
        let fields = self.repository.list_fields_by_table_uuid_in_tx(transaction, table_uuid).await?;
        let table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));
        let columns = fields.iter().map(|field| {
            let name = sanitize_sql_identifier(&field.normalized_name);
            format!("{name}::text AS \"{name}\"")
        }).collect::<Vec<_>>();
        let id = parse_record_id(record_id)?;
        let sql = format!("SELECT {} FROM {table_name} WHERE id = {id} LIMIT 1", columns.join(", "));
        let rows = transaction.query_all(Statement::from_string(DatabaseBackend::Postgres, sql))
            .await.map_err(AppError::from)?;
        rows.first().map(|row| record_from_row(&fields, table_uuid, row)).transpose()
    }

    pub async fn get_record(
        &self,
        table_uuid: Uuid,
        record_id: String,
    ) -> Result<CustomTableRecordResponse, AppError> {
        self.get_record_on_connection(self.repository.db(), table_uuid, record_id)
            .await
    }

    pub async fn get_record_with_filter(
        &self,
        table_uuid: Uuid,
        record_id: String,
        role_filter: Option<Value>,
    ) -> Result<CustomTableRecordResponse, AppError> {
        self.ensure_record_matches_filter(
            self.repository.db(),
            table_uuid,
            &record_id,
            role_filter.as_ref(),
        )
        .await?;
        self.get_record_on_connection(self.repository.db(), table_uuid, record_id)
            .await
    }

    pub async fn list_records_by_table_with_filter(
        &self,
        table_uuid: Uuid,
        request_filter: Option<Value>,
        role_filter: Option<Value>,
        offset: Option<u64>,
        limit: Option<u64>,
    ) -> Result<CustomTableRecordsResponse, AppError> {
        let filters = match (request_filter, role_filter) {
            (Some(request), Some(role)) => Some(serde_json::json!({
                "$and": [request, role]
            })),
            (Some(request), None) => Some(request),
            (None, Some(role)) => Some(role),
            (None, None) => None,
        };

        self.list_records_by_table(table_uuid, filters, offset, limit)
            .await
    }

    async fn ensure_record_matches_filter<C: ConnectionTrait + Sync>(
        &self,
        connection: &C,
        table_uuid: Uuid,
        record_id: &str,
        role_filter: Option<&Value>,
    ) -> Result<(), AppError> {
        let Some(role_filter) = role_filter else {
            // None signifie explicitement qu'aucune restriction de ligne n'est définie.
            return Ok(());
        };

        let table = self
            .repository
            .find_table_by_uuid(table_uuid)
            .await?
            .ok_or_else(|| AppError::Validation(format!("table {} not found", table_uuid)))?;
        let fields = self.repository.list_fields_by_table_uuid(table_uuid).await?;
        let safe_table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));
        let id = parse_record_id(record_id)?;
        let filter = serde_json::json!({
            "$and": [
                { "id": { "eq": id } },
                role_filter
            ]
        });

        let relation_contexts = self
            .load_relation_filter_contexts(&fields, &filter)
            .await?;
        let resolved_filter = self
            .resolve_filter_bindings(&fields, &filter, &relation_contexts)
            .await?;
        let where_clause = build_sql_filter_expression(
            &fields,
            &resolved_filter,
            &relation_contexts,
            &safe_table_name,
            0,
        )?;

        let row = connection
            .query_one(Statement::from_string(
                DatabaseBackend::Postgres,
                format!("SELECT 1 FROM {safe_table_name} WHERE {where_clause} LIMIT 1"),
            ))
            .await
            .map_err(AppError::from)?;

        if row.is_none() {
            return Err(AppError::RecordRestricted);
        }

        Ok(())
    }

    async fn get_record_in_transaction(
        &self,
        transaction: &DatabaseTransaction,
        table_uuid: Uuid,
        record_id: String,
    ) -> Result<CustomTableRecordResponse, AppError> {
        let table = self.repository.find_table_by_uuid_in_tx(transaction, table_uuid).await?
            .ok_or_else(|| AppError::Validation(format!("table {} not found", table_uuid)))?;
        let fields = self.repository.list_fields_by_table_uuid_in_tx(transaction, table_uuid).await?;
        let table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));
        let columns = fields.iter().map(|field| {
            let name = sanitize_sql_identifier(&field.normalized_name);
            format!("{name}::text AS \"{name}\"")
        }).collect::<Vec<_>>();
        let id = parse_record_id(&record_id)?;
        let sql = format!("SELECT {} FROM {table_name} WHERE id = {id} LIMIT 1", columns.join(", "));
        let rows = transaction.query_all(Statement::from_string(DatabaseBackend::Postgres, sql))
            .await.map_err(AppError::from)?;
        let row = rows.into_iter().next()
            .ok_or_else(|| AppError::Validation(format!("record {} not found", record_id)))?;
        record_from_row(&fields, table_uuid, &row)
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
        self.create_record_with_filter(table_uuid, payload, None).await
    }

    pub async fn create_record_with_filter(
        &self,
        table_uuid: Uuid,
        payload: serde_json::Value,
        role_filter: Option<Value>,
    ) -> Result<CustomTableRecordResponse, AppError> {
        let transaction = self.repository.db().begin().await?;
        let result: Result<CustomTableRecordResponse, AppError> = async {
            let record = self
                .create_record_in_transaction(table_uuid, payload, &transaction)
                .await?;

            self.ensure_record_matches_filter(
                &transaction,
                table_uuid,
                &record.id.to_string(),
                role_filter.as_ref(),
            )
            .await?;

            Ok(record)
        }
        .await;

        match result {
            Ok(record) => {
                transaction.commit().await.map_err(AppError::from)?;
                Ok(record)
            }
            Err(error) => {
                transaction.rollback().await.map_err(AppError::from)?;
                Err(error)
            }
        }
    }

    pub async fn create_record_in_transaction(
        &self,
        table_uuid: Uuid,
        payload: serde_json::Value,
        transaction: &DatabaseTransaction,
    ) -> Result<CustomTableRecordResponse, AppError> {
        let table = self
            .repository
            .find_table_by_uuid_in_tx(transaction, table_uuid)
            .await?
            .ok_or(AppError::Validation(format!(
                "table {} not found",
                table_uuid
            )))?;

        let fields = self
            .repository
            .list_fields_by_table_uuid_in_tx(transaction, table_uuid)
            .await?;

        let table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));

        let mut payload_obj = payload.as_object().cloned().ok_or_else(|| {
            AppError::Validation("record payload must be a JSON object".to_string())
        })?;

        for field in &fields {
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
                    self.resolve_relation_multiple_value(field, &value, transaction, None)
                        .await?
                } else {
                    value
                };
                payload_obj.insert(field.normalized_name.clone(), value);
            } else {
                payload_obj.remove(&field.normalized_name);
                payload_obj.remove(&field.name);
            }
        }

        calculate_record_fields(&fields, &mut payload_obj)?;
        validate_record_against_fields(
            &serde_json::Value::Object(payload_obj.clone()),
            &fields,
            true,
        )?;

        let mut column_names = Vec::new();
        let mut value_literals = Vec::new();

        for field in &fields {
            let field_type = FieldType::from_str(&field.r#type)
                .map_err(|err| AppError::Validation(err.to_string()))?;
            let key = field.normalized_name.clone();
            let value = payload_obj
                .get(&key)
                .or_else(|| payload_obj.get(&field.name));

            let Some(value) = value else {
                if field.is_required
                    && !matches!(field_type, FieldType::Id | FieldType::CreatedAt | FieldType::UpdatedAt)
                {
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
            .query_one(Statement::from_string(
                DatabaseBackend::Postgres,
                insert_sql,
            ))
            .await
            .map_err(AppError::from)?
            .ok_or_else(|| {
                AppError::Database(sea_orm::DbErr::Custom(
                    "insert query returned no record id".to_string(),
                ))
            })?;
        let record_id: String = inserted_row.try_get("", "id").map_err(AppError::from)?;
        let record_id = parse_record_id(&record_id)?;

        // Explicit IDs are used by data migrations/imports. Keep the identity sequence
        // ahead of the highest imported ID so subsequent generated IDs do not collide.
        if payload_obj.contains_key("id") {
            let sequence_table_name = format!("custom_table_{}", table.slug);
            let sync_sequence_sql = format!(
                "SELECT setval(pg_get_serial_sequence('{}', 'id'), GREATEST(COALESCE((SELECT MAX(id) FROM {table_name}), 1), 1), true)",
                sequence_table_name.replace('\'', "''")
            );
            transaction
                .query_one(Statement::from_string(DatabaseBackend::Postgres, sync_sequence_sql))
                .await
                .map_err(AppError::from)?;
        }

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
        let select_columns = fields.iter().map(|field| {
            let column_name = sanitize_sql_identifier(&field.normalized_name);
            format!("{column_name}::text AS \"{column_name}\"")
        }).collect::<Vec<_>>();
        let row = transaction.query_one(Statement::from_string(
            DatabaseBackend::Postgres,
            format!(
                "SELECT {} FROM {table_name} WHERE id = {record_id} LIMIT 1",
                select_columns.join(", ")
            ),
        )).await.map_err(AppError::from)?
            .ok_or_else(|| AppError::Validation(format!("record {} not found", record_id)))?;
        let record = record_from_row(&fields, table_uuid, &row)?;
        for field in &fields {
            if field.normalized_name == "id" {
                continue;
            }
            let field_type = FieldType::from_str(&field.r#type)
                .map_err(|err| AppError::Validation(err.to_string()))?;
            field_type
                .after_record_create(record.values.get(&field.normalized_name), &field.props)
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
                self.ensure_related_record_exists(related_table_uuid, record_id, transaction)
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
                let related_record = Box::pin(self.create_record_in_transaction(
                    related_table_uuid,
                    Value::Object(record_object.clone()),
                    transaction,
                ))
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
        self.update_record_with_filter(table_uuid, record_id, payload, None)
            .await
    }

    pub async fn update_record_with_filter(
        &self,
        table_uuid: Uuid,
        record_id: String,
        payload: serde_json::Value,
        role_filter: Option<Value>,
    ) -> Result<CustomTableRecordResponse, AppError> {
        let transaction = self.repository.db().begin().await?;
        let result: Result<CustomTableRecordResponse, AppError> = async {
            self.ensure_record_matches_filter(
                &transaction,
                table_uuid,
                &record_id,
                role_filter.as_ref(),
            )
            .await?;

            let updated = self
                .update_record_in_transaction(
                    table_uuid,
                    record_id.clone(),
                    payload,
                    &transaction,
                )
                .await?;

            // Évite qu'une mise à jour fasse sortir l'enregistrement du périmètre
            // tout en renvoyant son contenu à l'appelant.
            self.ensure_record_matches_filter(
                &transaction,
                table_uuid,
                &record_id,
                role_filter.as_ref(),
            )
            .await?;

            Ok(updated)
        }
        .await;

        match result {
            Ok(record) => {
                transaction.commit().await.map_err(AppError::from)?;
                Ok(record)
            }
            Err(error) => {
                transaction.rollback().await.map_err(AppError::from)?;
                Err(error)
            }
        }
    }

    pub async fn update_record_in_transaction(
        &self,
        table_uuid: Uuid,
        record_id: String,
        payload: serde_json::Value,
        transaction: &DatabaseTransaction,
    ) -> Result<CustomTableRecordResponse, AppError> {
        let table = self
            .repository
            .find_table_by_uuid_in_tx(transaction, table_uuid)
            .await?
            .ok_or(AppError::Validation(format!(
                "table {} not found",
                table_uuid
            )))?;

        let fields = self
            .repository
            .list_fields_by_table_uuid_in_tx(transaction, table_uuid)
            .await?;
        let existing = self
            .get_record_in_transaction(transaction, table_uuid, record_id.clone())
            .await?;
        let payload_obj = payload.as_object().ok_or_else(|| {
            AppError::Validation("record payload must be a JSON object".to_string())
        })?;
        let mut next_values = serde_json::Map::new();
        let mut line_records_to_delete = Vec::new();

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
                    let resolved = self
                        .resolve_relation_multiple_value(
                            field,
                            &next,
                            transaction,
                            Some(&linked_record_ids),
                        )
                        .await?;
                    if is_line_management_enabled(&field.props)? {
                        let retained_ids = resolved
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(Value::as_i64)
                            .collect::<HashSet<_>>();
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
                        line_records_to_delete.extend(
                            linked_record_ids
                                .difference(&retained_ids)
                                .map(|record_id| (related_table_uuid, *record_id)),
                        );
                    }
                    resolved
                } else {
                    next
                };
                field_type
                    .validate_value(&next, &field.props)
                    .map_err(|err| AppError::Validation(err.to_string()))?;
                next_values.insert(field.normalized_name.clone(), next);
            }
        }

        let mut calculated_values = existing.values.as_object().cloned().unwrap_or_default();
        calculated_values.extend(next_values.clone());
        calculate_record_fields(&fields, &mut calculated_values)?;
        for field in &fields {
            if FieldType::from_str(&field.r#type)
                .map_err(|err| AppError::Validation(err.to_string()))?
                == FieldType::Calculation
            {
                if let Some(value) = calculated_values.get(&field.normalized_name) {
                    next_values.insert(field.normalized_name.clone(), value.clone());
                }
            }
        }

        validate_record_against_fields(
            &serde_json::Value::Object(next_values.clone()),
            &fields,
            false,
        )?;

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
            .get_record_in_transaction(transaction, table_uuid, record_id)
            .await?;
        let mut deleted_line_records = HashSet::new();
        for (related_table_uuid, related_record_id) in line_records_to_delete {
            self.delete_record_in_transaction(
                related_table_uuid,
                related_record_id.to_string(),
                transaction,
                &mut deleted_line_records,
            )
            .await?;
        }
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
        self.delete_record_with_filter(table_uuid, record_id, None).await
    }

    pub async fn delete_record_with_filter(
        &self,
        table_uuid: Uuid,
        record_id: String,
        role_filter: Option<Value>,
    ) -> Result<(), AppError> {
        let transaction = self.repository.db().begin().await?;
        let result: Result<(), AppError> = async {
            self.ensure_record_matches_filter(
                &transaction,
                table_uuid,
                &record_id,
                role_filter.as_ref(),
            )
            .await?;

            let mut deleted_records = HashSet::new();
            self.delete_record_in_transaction(
                table_uuid,
                record_id,
                &transaction,
                &mut deleted_records,
            )
            .await
        }
        .await;

        match result {
            Ok(()) => {
                transaction.commit().await.map_err(AppError::from)?;
                Ok(())
            }
            Err(error) => {
                transaction.rollback().await.map_err(AppError::from)?;
                Err(error)
            }
        }
    }

    async fn delete_record_in_transaction(
        &self,
        table_uuid: Uuid,
        record_id: String,
        transaction: &DatabaseTransaction,
        deleted_records: &mut HashSet<(Uuid, i64)>,
    ) -> Result<(), AppError> {
        let record_id_value = parse_record_id(&record_id)?;
        if !deleted_records.insert((table_uuid, record_id_value)) {
            return Ok(());
        }

        let table = self
            .repository
            .find_table_by_uuid_in_tx(transaction, table_uuid)
            .await?
            .ok_or_else(|| AppError::Validation(format!("table {} not found", table_uuid)))?;

        let fields = self
            .repository
            .list_fields_by_table_uuid_in_tx(transaction, table_uuid)
            .await?;
        let record = self
            .get_record_in_transaction(transaction, table_uuid, record_id.clone())
            .await?;
        for field in &fields {
            if field.normalized_name == "id" {
                continue;
            }
            let field_type = FieldType::from_str(&field.r#type)
                .map_err(|err| AppError::Validation(err.to_string()))?;
            field_type
                .before_record_delete(record.values.get(&field.normalized_name), &field.props)
                .map_err(|err| AppError::Validation(err.to_string()))?;
        }

        for field in &fields {
            if FieldType::from_str(&field.r#type)
                .map_err(|err| AppError::Validation(err.to_string()))?
                != FieldType::RelationMultiple
                || !is_line_management_enabled(&field.props)?
            {
                continue;
            }

            let Some(value) = record.values.get(&field.normalized_name) else {
                continue;
            };
            if value.is_null() {
                continue;
            }
            let child_ids = value.as_array().ok_or_else(|| {
                AppError::Validation(format!(
                    "line-managed relation '{}' must contain an array of record IDs",
                    field.name
                ))
            })?;
            let child_table_uuid = field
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

            for child_id in child_ids {
                let child_id = child_id.as_i64().filter(|id| *id > 0).ok_or_else(|| {
                    AppError::Validation(format!(
                        "line-managed relation '{}' contains an invalid record ID",
                        field.name
                    ))
                })?;
                Box::pin(self.delete_record_in_transaction(
                    child_table_uuid,
                    child_id.to_string(),
                    transaction,
                    deleted_records,
                ))
                .await?;
            }
        }

        let id_literal = record_id_value;
        let safe_table_name = sanitize_sql_identifier(&format!("custom_table_{}", table.slug));
        let sql = format!("DELETE FROM {safe_table_name} WHERE id = {id_literal}");

        delete_relation_multiple_links_for_fields(transaction, &fields, Some(record_id_value))
            .await?;
        transaction
            .execute(Statement::from_string(DatabaseBackend::Postgres, sql))
            .await
            .map_err(AppError::from)?;

        for field in &fields {
            if field.normalized_name == "id" {
                continue;
            }
            let field_type = FieldType::from_str(&field.r#type)
                .map_err(|err| AppError::Validation(err.to_string()))?;
            field_type
                .after_record_delete(record.values.get(&field.normalized_name), &field.props)
                .map_err(|err| AppError::Validation(err.to_string()))?;
        }

        Ok(())
    }
}

fn is_line_management_enabled(props: &Value) -> Result<bool, AppError> {
    match props.get("line_management") {
        None | Some(Value::Null) => Ok(false),
        Some(config) => config
            .as_object()
            .and_then(|config| config.get("enabled"))
            .and_then(Value::as_bool)
            .ok_or_else(|| {
                AppError::Validation("line_management.enabled must be a boolean".to_string())
            }),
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

const MAX_RELATION_FILTER_DEPTH: usize = 7;

struct RelatedTableFilterContext {
    table_name: String,
    fields: Vec<custom_table_fields::Model>,
}


fn collect_query_filter_statistics(
    table_uuid: Uuid,
    fields: &[custom_table_fields::Model],
    filter: &Value,
    relation_contexts: &HashMap<Uuid, RelatedTableFilterContext>,
    measurement: &mut QueryMeasurement,
) -> Result<(), AppError> {
    let filter = normalize_filter_expression(filter);
    let object = filter.as_object().ok_or_else(|| {
        AppError::Validation("filter must be a JSON object".to_string())
    })?;

    if let Some(children) = object.get("$and").or_else(|| object.get("$or")) {
        let children = children.as_array().ok_or_else(|| {
            AppError::Validation("logical filter must be an array".to_string())
        })?;
        for child in children {
            collect_query_filter_statistics(table_uuid, fields, child, relation_contexts, measurement)?;
        }
        return Ok(());
    }

    if let Some(child) = object.get("$not") {
        return collect_query_filter_statistics(table_uuid, fields, child, relation_contexts, measurement);
    }

    for (key, condition) in object {
        if key.starts_with('$') { continue; }
        let field_key = key.strip_prefix("bind:").unwrap_or(key);
        let field = find_field_by_key(fields, field_key)?;
        if let Some(context) = relation_contexts.get(&field.uuid) {
            if condition.is_object() && !is_relation_operator_object(condition) {
                let related_table_uuid = field.props.get("table_uuid")
                    .and_then(Value::as_str)
                    .and_then(|value| Uuid::parse_str(value).ok())
                    .ok_or_else(|| AppError::Validation(format!(
                        "relation field '{}' has an invalid table_uuid", field.name
                    )))?;
                collect_query_filter_statistics(
                    related_table_uuid, &context.fields, condition, relation_contexts, measurement,
                )?;
                continue;
            }
        }
        if let Some(operators) = condition.as_object() {
            for operator in operators.keys() {
                measurement.add_field(
                    table_uuid, field.uuid, field.r#type.clone(),
                    operator.trim_start_matches('$').to_string(),
                );
            }
        } else {
            measurement.add_field(table_uuid, field.uuid, field.r#type.clone(), "equals");
        }
    }
    Ok(())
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
    depth: usize,
) -> Result<String, AppError> {
    let filter = normalize_filter_expression(filter);
    let object = filter
        .as_object()
        .ok_or_else(|| AppError::Validation("filter must be a JSON object".to_string()))?;

    if let Some(and_filters) = object.get("$and") {
        let filters = and_filters
            .as_array()
            .ok_or_else(|| AppError::Validation("$and must be an array".to_string()))?;

        let clauses = filters
            .iter()
            .map(|child| {
                build_sql_filter_expression(fields, child, relation_contexts, table_name, depth)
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
                build_sql_filter_expression(fields, child, relation_contexts, table_name, depth)
            })
            .collect::<Result<Vec<_>, _>>()?;

        return Ok(format!("({})", clauses.join(" OR ")));
    }

    if let Some(not_filter) = object.get("$not") {
        let clause =
            build_sql_filter_expression(fields, not_filter, relation_contexts, table_name, depth)?;

        return Ok(format!("NOT ({clause})"));
    }

    let mut clauses = Vec::new();

    for (field_key, raw_condition) in object {
        if field_key.starts_with('$') {
            continue;
        }

        let field = find_field_by_key(fields, field_key)?;

        let field_type = FieldType::from_str(&field.r#type)
            .map_err(|err| AppError::Validation(err.to_string()))?;

        // Relation imbriquée : on descend dans la table liée.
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

            let related_alias = format!("related_record_{depth}");
            let link_alias = format!("relation_link_{depth}");

            let related_filter = build_sql_filter_expression(
                &context.fields,
                raw_condition,
                relation_contexts,
                &related_alias,
                depth + 1,
            )?;

            let relation_sql = if field_type == FieldType::Relation {
                let source_column = sanitize_sql_identifier(&field.normalized_name);

                format!(
                    "EXISTS (
                        SELECT 1
                        FROM {} AS {related_alias}
                        WHERE {related_alias}.id::BIGINT =
                            {table_name}.{source_column}
                        AND {related_filter}
                    )",
                    context.table_name
                )
            } else {
                format!(
                    "EXISTS (
                        SELECT 1
                        FROM relation_multiple_values AS {link_alias}
                        JOIN {} AS {related_alias}
                            ON {related_alias}.id::BIGINT =
                               {link_alias}.related_record_id
                        WHERE {link_alias}.field_uuid = '{}'
                          AND {link_alias}.source_record_id =
                              {table_name}.id::BIGINT
                          AND {related_filter}
                    )",
                    context.table_name, field.uuid
                )
            };

            clauses.push(relation_sql);
            continue;
        }

        let column_name = sanitize_sql_identifier(&field.normalized_name);

        let definition = resolve_field_definition(field_type.as_str())
            .map_err(|err| AppError::Validation(err.to_string()))?;

        let clause = if let Some(operators) = raw_condition.as_object() {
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
                            depth,
                        );
                    }

                    let sql = definition
                        .build_sql_filter(&column_name, operator, expected_value)
                        .map_err(|err| AppError::Validation(err.to_string()))?;

                    Ok(qualify_sql_column(&sql, &column_name, table_name))
                })
                .collect::<Result<Vec<_>, AppError>>()?;

            format!("({})", sub_clauses.join(" AND "))
        } else {
            if field_type == FieldType::RelationMultiple {
                return Err(AppError::Validation(
                    "relation_multiple filters require contains or in".to_string(),
                ));
            }

            let sql = definition
                .build_sql_filter(&column_name, FieldFilterOperator::Eq, raw_condition)
                .map_err(|err| AppError::Validation(err.to_string()))?;

            qualify_sql_column(&sql, &column_name, table_name)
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
    let field_key = field_key.strip_prefix("bind:").unwrap_or(field_key);

    let field_key =
        validate_field_name(field_key).map_err(|error| AppError::Validation(error.to_string()))?;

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
    let object = filter
        .as_object()
        .ok_or_else(|| AppError::Validation("filter must be a JSON object".to_string()))?;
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
    depth: usize,
) -> Result<String, AppError> {
    let field_uuid = field.uuid;
    let link_alias = format!("relation_link_filter_{depth}");

    let condition = match operator {
        FieldFilterOperator::Contains => {
            let id = expected.as_i64().filter(|id| *id > 0).ok_or_else(|| {
                AppError::Validation("contains requires a positive record ID".to_string())
            })?;

            format!("{link_alias}.related_record_id = {id}")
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
                "{link_alias}.related_record_id IN ({})",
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
        "EXISTS (
            SELECT 1
            FROM relation_multiple_values AS {link_alias}
            WHERE {link_alias}.field_uuid = '{field_uuid}'
              AND {link_alias}.source_record_id = {table_name}.id::BIGINT
              AND {condition}
        )"
    ))
}

fn validate_allowed_field_key(value: &str) -> Result<String, AppError> {
    validate_field_name(value).map_err(|err| AppError::Validation(err.to_string()))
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

fn calculate_record_fields(
    fields: &[custom_table_fields::Model],
    values: &mut serde_json::Map<String, Value>,
) -> Result<(), AppError> {
    let mut resolved = HashSet::new();
    let mut resolving = HashSet::new();

    for field in fields {
        let field_type = FieldType::from_str(&field.r#type)
            .map_err(|error| AppError::Validation(error.to_string()))?;
        if field_type == FieldType::Calculation {
            resolve_calculation_field(
                &field.normalized_name,
                fields,
                values,
                &mut resolved,
                &mut resolving,
            )?;
        }
    }

    Ok(())
}

fn resolve_calculation_field(
    field_name: &str,
    fields: &[custom_table_fields::Model],
    values: &mut serde_json::Map<String, Value>,
    resolved: &mut HashSet<String>,
    resolving: &mut HashSet<String>,
) -> Result<(), AppError> {
    if resolved.contains(field_name) {
        return Ok(());
    }
    if !resolving.insert(field_name.to_string()) {
        return Err(AppError::Validation(format!(
            "circular calculation dependency involving field '{}'",
            field_name
        )));
    }

    let field = fields
        .iter()
        .find(|field| field.normalized_name == field_name)
        .ok_or_else(|| {
            AppError::Validation(format!("calculation field '{}' was not found", field_name))
        })?;
    let field_type = FieldType::from_str(&field.r#type)
        .map_err(|error| AppError::Validation(error.to_string()))?;
    field_type
        .validate_props(&field.props)
        .map_err(|error| AppError::Validation(error.to_string()))?;

    let left_name = crate::custom_tables::field_types::calculation::required_field_name(
        &field.props,
        "left_field",
    )
    .map_err(|error| AppError::Validation(error.to_string()))?;
    let right_name = crate::custom_tables::field_types::calculation::required_field_name(
        &field.props,
        "right_field",
    )
    .map_err(|error| AppError::Validation(error.to_string()))?;

    for operand_name in [left_name, right_name] {
        let operand = fields
            .iter()
            .find(|candidate| candidate.normalized_name == operand_name)
            .ok_or_else(|| {
                AppError::Validation(format!(
                    "calculation field '{}' references unknown field '{}'",
                    field_name, operand_name
                ))
            })?;
        let operand_type = FieldType::from_str(&operand.r#type)
            .map_err(|error| AppError::Validation(error.to_string()))?;
        match operand_type {
            FieldType::Number | FieldType::Decimal | FieldType::Id => {}
            FieldType::Calculation => {
                resolve_calculation_field(operand_name, fields, values, resolved, resolving)?
            }
            _ => {
                return Err(AppError::Validation(format!(
                    "calculation operand '{}' must be a number, decimal, id, or calculation field",
                    operand_name
                )))
            }
        }
    }

    let right_max = fields
        .iter()
        .find(|candidate| candidate.normalized_name == right_name)
        .and_then(|operand| operand.props.get("max"))
        .and_then(Value::as_f64);
    let result = crate::custom_tables::field_types::calculation::calculate_value(
        &field.props,
        values.get(left_name),
        values.get(right_name),
        right_max,
    )
    .map_err(|error| AppError::Validation(error.to_string()))?;
    values.insert(field.normalized_name.clone(), result);
    resolving.remove(field_name);
    resolved.insert(field_name.to_string());

    Ok(())
}

fn parse_sql_value_for_field(
    field: &custom_table_fields::Model,
    raw: &str,
) -> Result<Value, AppError> {
    let field_type = FieldType::from_str(&field.r#type).unwrap_or(FieldType::Text);

    Ok(match field_type {
        FieldType::Boolean => raw
            .parse::<bool>()
            .map(serde_json::Value::Bool)
            .unwrap_or(serde_json::Value::Null),
        FieldType::Number | FieldType::Decimal | FieldType::Calculation => raw
            .parse::<f64>()
            .map(|value| {
                let number =
                    if value.fract() == 0.0 && value >= i64::MIN as f64 && value <= i64::MAX as f64
                    {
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
        FieldType::CreatedAt | FieldType::UpdatedAt => {
            let timestamp = chrono::DateTime::parse_from_rfc3339(raw)
                .or_else(|_| chrono::DateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S%.f%#z"));
            timestamp
                .map(|value| {
                    Value::String(value.to_rfc3339_opts(chrono::SecondsFormat::Micros, true))
                })
                .map_err(|error| {
                    AppError::Validation(format!(
                        "database returned an invalid timestamp value: {error}"
                    ))
                })?
        }
        FieldType::Date
        | FieldType::DateTime
        | FieldType::Text
        | FieldType::Select
        | FieldType::Uuid
        | FieldType::Role => Value::String(raw.to_string()),
        FieldType::Relation => raw
            .parse::<i64>()
            .map(serde_json::Number::from)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        FieldType::MultiSelect | FieldType::Json | FieldType::RelationMultiple => {
            serde_json::from_str(raw).unwrap_or(Value::Null)
        }
    })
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
        let json = serde_json::to_string(value).map_err(|err| {
            AppError::Validation(format!("could not serialize JSON field: {err}"))
        })?;
        return Ok(format!("'{}'::JSONB", escape_sql_string(&json)));
    }

    sql_literal_for_value(value)
}

fn validate_record_against_fields(
    payload: &serde_json::Value,
    fields: &[custom_table_fields::Model],
    require_all_fields: bool,
) -> Result<(), AppError> {
    let obj = payload
        .as_object()
        .ok_or_else(|| AppError::Validation("record payload must be a JSON object".to_string()))?;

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
        } else if field.is_required
            && require_all_fields
            && !matches!(field_type, FieldType::CreatedAt | FieldType::UpdatedAt)
        {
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
            .transpose()?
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

fn qualify_sql_column(sql: &str, column_name: &str, table_name: &str) -> String {
    let mut result = String::with_capacity(sql.len() + table_name.len());
    let mut chars = sql.chars().peekable();
    let mut inside_string = false;

    while let Some(ch) = chars.next() {
        if ch == '\'' {
            result.push(ch);

            // Gérer les apostrophes échappées SQL ('')
            if inside_string && chars.peek() == Some(&'\'') {
                result.push(chars.next().unwrap());
                continue;
            }

            inside_string = !inside_string;
            continue;
        }

        if !inside_string
            && (ch.is_ascii_lowercase()
                || ch.is_ascii_uppercase()
                || ch.is_ascii_digit()
                || ch == '_')
        {
            let mut identifier = String::from(ch);

            while let Some(next) = chars.peek() {
                if next.is_ascii_lowercase()
                    || next.is_ascii_uppercase()
                    || next.is_ascii_digit()
                    || *next == '_'
                {
                    identifier.push(chars.next().unwrap());
                } else {
                    break;
                }
            }

            if identifier == column_name {
                result.push_str(table_name);
                result.push('.');
            }

            result.push_str(&identifier);
        } else {
            result.push(ch);
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use serde_json::json;

    fn field(name: &str, field_type: &str, props: Value) -> custom_table_fields::Model {
        custom_table_fields::Model {
            uuid: Uuid::new_v4(),
            table_uuid: Uuid::new_v4(),
            name: name.to_string(),
            normalized_name: name.to_string(),
            r#type: field_type.to_string(),
            is_unique: false,
            is_required: false,
            props,
            created_at: Utc::now().fixed_offset(),
            updated_at: Utc::now().fixed_offset(),
        }
    }

    #[test]
    fn calculation_fields_resolve_dependencies_before_their_consumers() {
        let fields = vec![
            field(
                "total",
                "calculation",
                json!({
                    "left_field": "subtotal",
                    "right_field": "shipping",
                    "operation": "add"
                }),
            ),
            field(
                "subtotal",
                "calculation",
                json!({
                    "left_field": "price",
                    "right_field": "quantity",
                    "operation": "multiply"
                }),
            ),
            field("price", "number", json!({})),
            field("quantity", "number", json!({})),
            field("shipping", "number", json!({})),
        ];
        let mut values = json!({
            "price": 10,
            "shipping": 3
        })
        .as_object()
        .cloned()
        .unwrap();

        calculate_record_fields(&fields, &mut values).unwrap();

        assert_eq!(values.get("subtotal"), Some(&json!(0.0)));
        assert_eq!(values.get("total"), Some(&json!(3.0)));
    }

    #[test]
    fn calculation_fields_reject_circular_dependencies() {
        let fields = vec![
            field(
                "first",
                "calculation",
                json!({
                    "left_field": "second",
                    "right_field": "amount",
                    "operation": "add"
                }),
            ),
            field(
                "second",
                "calculation",
                json!({
                    "left_field": "first",
                    "right_field": "amount",
                    "operation": "add"
                }),
            ),
            field("amount", "number", json!({})),
        ];
        let mut values = json!({"amount": 1}).as_object().cloned().unwrap();

        assert!(calculate_record_fields(&fields, &mut values).is_err());
    }
}
) {
            continue;
        }

        let field_key = key.strip_prefix("bind:").unwrap_or(key);
        let field = find_field_by_key(fields, field_key)?;

        if let Some(context) = relation_contexts.get(&field.uuid) {
            if condition.is_object() && !is_relation_operator_object(condition) {
                let related_table_uuid = field
                    .props
                    .get("table_uuid")
                    .and_then(Value::as_str)
                    .and_then(|value| Uuid::parse_str(value).ok())
                    .ok_or_else(|| AppError::Validation(format!(
                        "relation field '{}' has an invalid table_uuid", field.name
                    )))?;
                collect_query_filter_statistics(
                    related_table_uuid,
                    &context.fields,
                    condition,
                    relation_contexts,
                    measurement,
                )?;
                continue;
            }
        }

        if let Some(operators) = condition.as_object() {
            for operator in operators.keys() {
                measurement.add_field(
                    table_uuid,
                    field.uuid,
                    field.r#type.clone(),
                    operator.trim_start_matches('(filter: &Value) -> &Value {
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
    depth: usize,
) -> Result<String, AppError> {
    let filter = normalize_filter_expression(filter);
    let object = filter
        .as_object()
        .ok_or_else(|| AppError::Validation("filter must be a JSON object".to_string()))?;

    if let Some(and_filters) = object.get("$and") {
        let filters = and_filters
            .as_array()
            .ok_or_else(|| AppError::Validation("$and must be an array".to_string()))?;

        let clauses = filters
            .iter()
            .map(|child| {
                build_sql_filter_expression(fields, child, relation_contexts, table_name, depth)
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
                build_sql_filter_expression(fields, child, relation_contexts, table_name, depth)
            })
            .collect::<Result<Vec<_>, _>>()?;

        return Ok(format!("({})", clauses.join(" OR ")));
    }

    if let Some(not_filter) = object.get("$not") {
        let clause =
            build_sql_filter_expression(fields, not_filter, relation_contexts, table_name, depth)?;

        return Ok(format!("NOT ({clause})"));
    }

    let mut clauses = Vec::new();

    for (field_key, raw_condition) in object {
        if field_key.starts_with('$') {
            continue;
        }

        let field = find_field_by_key(fields, field_key)?;

        let field_type = FieldType::from_str(&field.r#type)
            .map_err(|err| AppError::Validation(err.to_string()))?;

        // Relation imbriquée : on descend dans la table liée.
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

            let related_alias = format!("related_record_{depth}");
            let link_alias = format!("relation_link_{depth}");

            let related_filter = build_sql_filter_expression(
                &context.fields,
                raw_condition,
                relation_contexts,
                &related_alias,
                depth + 1,
            )?;

            let relation_sql = if field_type == FieldType::Relation {
                let source_column = sanitize_sql_identifier(&field.normalized_name);

                format!(
                    "EXISTS (
                        SELECT 1
                        FROM {} AS {related_alias}
                        WHERE {related_alias}.id::BIGINT =
                            {table_name}.{source_column}
                        AND {related_filter}
                    )",
                    context.table_name
                )
            } else {
                format!(
                    "EXISTS (
                        SELECT 1
                        FROM relation_multiple_values AS {link_alias}
                        JOIN {} AS {related_alias}
                            ON {related_alias}.id::BIGINT =
                               {link_alias}.related_record_id
                        WHERE {link_alias}.field_uuid = '{}'
                          AND {link_alias}.source_record_id =
                              {table_name}.id::BIGINT
                          AND {related_filter}
                    )",
                    context.table_name, field.uuid
                )
            };

            clauses.push(relation_sql);
            continue;
        }

        let column_name = sanitize_sql_identifier(&field.normalized_name);

        let definition = resolve_field_definition(field_type.as_str())
            .map_err(|err| AppError::Validation(err.to_string()))?;

        let clause = if let Some(operators) = raw_condition.as_object() {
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
                            depth,
                        );
                    }

                    let sql = definition
                        .build_sql_filter(&column_name, operator, expected_value)
                        .map_err(|err| AppError::Validation(err.to_string()))?;

                    Ok(qualify_sql_column(&sql, &column_name, table_name))
                })
                .collect::<Result<Vec<_>, AppError>>()?;

            format!("({})", sub_clauses.join(" AND "))
        } else {
            if field_type == FieldType::RelationMultiple {
                return Err(AppError::Validation(
                    "relation_multiple filters require contains or in".to_string(),
                ));
            }

            let sql = definition
                .build_sql_filter(&column_name, FieldFilterOperator::Eq, raw_condition)
                .map_err(|err| AppError::Validation(err.to_string()))?;

            qualify_sql_column(&sql, &column_name, table_name)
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
    let field_key = field_key.strip_prefix("bind:").unwrap_or(field_key);

    let field_key =
        validate_field_name(field_key).map_err(|error| AppError::Validation(error.to_string()))?;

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
    let object = filter
        .as_object()
        .ok_or_else(|| AppError::Validation("filter must be a JSON object".to_string()))?;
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
    depth: usize,
) -> Result<String, AppError> {
    let field_uuid = field.uuid;
    let link_alias = format!("relation_link_filter_{depth}");

    let condition = match operator {
        FieldFilterOperator::Contains => {
            let id = expected.as_i64().filter(|id| *id > 0).ok_or_else(|| {
                AppError::Validation("contains requires a positive record ID".to_string())
            })?;

            format!("{link_alias}.related_record_id = {id}")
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
                "{link_alias}.related_record_id IN ({})",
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
        "EXISTS (
            SELECT 1
            FROM relation_multiple_values AS {link_alias}
            WHERE {link_alias}.field_uuid = '{field_uuid}'
              AND {link_alias}.source_record_id = {table_name}.id::BIGINT
              AND {condition}
        )"
    ))
}

fn validate_allowed_field_key(value: &str) -> Result<String, AppError> {
    validate_field_name(value).map_err(|err| AppError::Validation(err.to_string()))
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

fn calculate_record_fields(
    fields: &[custom_table_fields::Model],
    values: &mut serde_json::Map<String, Value>,
) -> Result<(), AppError> {
    let mut resolved = HashSet::new();
    let mut resolving = HashSet::new();

    for field in fields {
        let field_type = FieldType::from_str(&field.r#type)
            .map_err(|error| AppError::Validation(error.to_string()))?;
        if field_type == FieldType::Calculation {
            resolve_calculation_field(
                &field.normalized_name,
                fields,
                values,
                &mut resolved,
                &mut resolving,
            )?;
        }
    }

    Ok(())
}

fn resolve_calculation_field(
    field_name: &str,
    fields: &[custom_table_fields::Model],
    values: &mut serde_json::Map<String, Value>,
    resolved: &mut HashSet<String>,
    resolving: &mut HashSet<String>,
) -> Result<(), AppError> {
    if resolved.contains(field_name) {
        return Ok(());
    }
    if !resolving.insert(field_name.to_string()) {
        return Err(AppError::Validation(format!(
            "circular calculation dependency involving field '{}'",
            field_name
        )));
    }

    let field = fields
        .iter()
        .find(|field| field.normalized_name == field_name)
        .ok_or_else(|| {
            AppError::Validation(format!("calculation field '{}' was not found", field_name))
        })?;
    let field_type = FieldType::from_str(&field.r#type)
        .map_err(|error| AppError::Validation(error.to_string()))?;
    field_type
        .validate_props(&field.props)
        .map_err(|error| AppError::Validation(error.to_string()))?;

    let left_name = crate::custom_tables::field_types::calculation::required_field_name(
        &field.props,
        "left_field",
    )
    .map_err(|error| AppError::Validation(error.to_string()))?;
    let right_name = crate::custom_tables::field_types::calculation::required_field_name(
        &field.props,
        "right_field",
    )
    .map_err(|error| AppError::Validation(error.to_string()))?;

    for operand_name in [left_name, right_name] {
        let operand = fields
            .iter()
            .find(|candidate| candidate.normalized_name == operand_name)
            .ok_or_else(|| {
                AppError::Validation(format!(
                    "calculation field '{}' references unknown field '{}'",
                    field_name, operand_name
                ))
            })?;
        let operand_type = FieldType::from_str(&operand.r#type)
            .map_err(|error| AppError::Validation(error.to_string()))?;
        match operand_type {
            FieldType::Number | FieldType::Decimal | FieldType::Id => {}
            FieldType::Calculation => {
                resolve_calculation_field(operand_name, fields, values, resolved, resolving)?
            }
            _ => {
                return Err(AppError::Validation(format!(
                    "calculation operand '{}' must be a number, decimal, id, or calculation field",
                    operand_name
                )))
            }
        }
    }

    let right_max = fields
        .iter()
        .find(|candidate| candidate.normalized_name == right_name)
        .and_then(|operand| operand.props.get("max"))
        .and_then(Value::as_f64);
    let result = crate::custom_tables::field_types::calculation::calculate_value(
        &field.props,
        values.get(left_name),
        values.get(right_name),
        right_max,
    )
    .map_err(|error| AppError::Validation(error.to_string()))?;
    values.insert(field.normalized_name.clone(), result);
    resolving.remove(field_name);
    resolved.insert(field_name.to_string());

    Ok(())
}

fn parse_sql_value_for_field(
    field: &custom_table_fields::Model,
    raw: &str,
) -> Result<Value, AppError> {
    let field_type = FieldType::from_str(&field.r#type).unwrap_or(FieldType::Text);

    Ok(match field_type {
        FieldType::Boolean => raw
            .parse::<bool>()
            .map(serde_json::Value::Bool)
            .unwrap_or(serde_json::Value::Null),
        FieldType::Number | FieldType::Decimal | FieldType::Calculation => raw
            .parse::<f64>()
            .map(|value| {
                let number =
                    if value.fract() == 0.0 && value >= i64::MIN as f64 && value <= i64::MAX as f64
                    {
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
        FieldType::CreatedAt | FieldType::UpdatedAt => {
            let timestamp = chrono::DateTime::parse_from_rfc3339(raw)
                .or_else(|_| chrono::DateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S%.f%#z"));
            timestamp
                .map(|value| {
                    Value::String(value.to_rfc3339_opts(chrono::SecondsFormat::Micros, true))
                })
                .map_err(|error| {
                    AppError::Validation(format!(
                        "database returned an invalid timestamp value: {error}"
                    ))
                })?
        }
        FieldType::Date
        | FieldType::DateTime
        | FieldType::Text
        | FieldType::Select
        | FieldType::Uuid
        | FieldType::Role => Value::String(raw.to_string()),
        FieldType::Relation => raw
            .parse::<i64>()
            .map(serde_json::Number::from)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        FieldType::MultiSelect | FieldType::Json | FieldType::RelationMultiple => {
            serde_json::from_str(raw).unwrap_or(Value::Null)
        }
    })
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
        let json = serde_json::to_string(value).map_err(|err| {
            AppError::Validation(format!("could not serialize JSON field: {err}"))
        })?;
        return Ok(format!("'{}'::JSONB", escape_sql_string(&json)));
    }

    sql_literal_for_value(value)
}

fn validate_record_against_fields(
    payload: &serde_json::Value,
    fields: &[custom_table_fields::Model],
    require_all_fields: bool,
) -> Result<(), AppError> {
    let obj = payload
        .as_object()
        .ok_or_else(|| AppError::Validation("record payload must be a JSON object".to_string()))?;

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
        } else if field.is_required
            && require_all_fields
            && !matches!(field_type, FieldType::CreatedAt | FieldType::UpdatedAt)
        {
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
            .transpose()?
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

fn qualify_sql_column(sql: &str, column_name: &str, table_name: &str) -> String {
    let mut result = String::with_capacity(sql.len() + table_name.len());
    let mut chars = sql.chars().peekable();
    let mut inside_string = false;

    while let Some(ch) = chars.next() {
        if ch == '\'' {
            result.push(ch);

            // Gérer les apostrophes échappées SQL ('')
            if inside_string && chars.peek() == Some(&'\'') {
                result.push(chars.next().unwrap());
                continue;
            }

            inside_string = !inside_string;
            continue;
        }

        if !inside_string
            && (ch.is_ascii_lowercase()
                || ch.is_ascii_uppercase()
                || ch.is_ascii_digit()
                || ch == '_')
        {
            let mut identifier = String::from(ch);

            while let Some(next) = chars.peek() {
                if next.is_ascii_lowercase()
                    || next.is_ascii_uppercase()
                    || next.is_ascii_digit()
                    || *next == '_'
                {
                    identifier.push(chars.next().unwrap());
                } else {
                    break;
                }
            }

            if identifier == column_name {
                result.push_str(table_name);
                result.push('.');
            }

            result.push_str(&identifier);
        } else {
            result.push(ch);
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use serde_json::json;

    fn field(name: &str, field_type: &str, props: Value) -> custom_table_fields::Model {
        custom_table_fields::Model {
            uuid: Uuid::new_v4(),
            table_uuid: Uuid::new_v4(),
            name: name.to_string(),
            normalized_name: name.to_string(),
            r#type: field_type.to_string(),
            is_unique: false,
            is_required: false,
            props,
            created_at: Utc::now().fixed_offset(),
            updated_at: Utc::now().fixed_offset(),
        }
    }

    #[test]
    fn calculation_fields_resolve_dependencies_before_their_consumers() {
        let fields = vec![
            field(
                "total",
                "calculation",
                json!({
                    "left_field": "subtotal",
                    "right_field": "shipping",
                    "operation": "add"
                }),
            ),
            field(
                "subtotal",
                "calculation",
                json!({
                    "left_field": "price",
                    "right_field": "quantity",
                    "operation": "multiply"
                }),
            ),
            field("price", "number", json!({})),
            field("quantity", "number", json!({})),
            field("shipping", "number", json!({})),
        ];
        let mut values = json!({
            "price": 10,
            "shipping": 3
        })
        .as_object()
        .cloned()
        .unwrap();

        calculate_record_fields(&fields, &mut values).unwrap();

        assert_eq!(values.get("subtotal"), Some(&json!(0.0)));
        assert_eq!(values.get("total"), Some(&json!(3.0)));
    }

    #[test]
    fn calculation_fields_reject_circular_dependencies() {
        let fields = vec![
            field(
                "first",
                "calculation",
                json!({
                    "left_field": "second",
                    "right_field": "amount",
                    "operation": "add"
                }),
            ),
            field(
                "second",
                "calculation",
                json!({
                    "left_field": "first",
                    "right_field": "amount",
                    "operation": "add"
                }),
            ),
            field("amount", "number", json!({})),
        ];
        let mut values = json!({"amount": 1}).as_object().cloned().unwrap();

        assert!(calculate_record_fields(&fields, &mut values).is_err());
    }
}
).to_string(),
                );
            }
        } else {
            measurement.add_field(table_uuid, field.uuid, field.r#type.clone(), "equals");
        }
    }

    Ok(())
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
    depth: usize,
) -> Result<String, AppError> {
    let filter = normalize_filter_expression(filter);
    let object = filter
        .as_object()
        .ok_or_else(|| AppError::Validation("filter must be a JSON object".to_string()))?;

    if let Some(and_filters) = object.get("$and") {
        let filters = and_filters
            .as_array()
            .ok_or_else(|| AppError::Validation("$and must be an array".to_string()))?;

        let clauses = filters
            .iter()
            .map(|child| {
                build_sql_filter_expression(fields, child, relation_contexts, table_name, depth)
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
                build_sql_filter_expression(fields, child, relation_contexts, table_name, depth)
            })
            .collect::<Result<Vec<_>, _>>()?;

        return Ok(format!("({})", clauses.join(" OR ")));
    }

    if let Some(not_filter) = object.get("$not") {
        let clause =
            build_sql_filter_expression(fields, not_filter, relation_contexts, table_name, depth)?;

        return Ok(format!("NOT ({clause})"));
    }

    let mut clauses = Vec::new();

    for (field_key, raw_condition) in object {
        if field_key.starts_with('$') {
            continue;
        }

        let field = find_field_by_key(fields, field_key)?;

        let field_type = FieldType::from_str(&field.r#type)
            .map_err(|err| AppError::Validation(err.to_string()))?;

        // Relation imbriquée : on descend dans la table liée.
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

            let related_alias = format!("related_record_{depth}");
            let link_alias = format!("relation_link_{depth}");

            let related_filter = build_sql_filter_expression(
                &context.fields,
                raw_condition,
                relation_contexts,
                &related_alias,
                depth + 1,
            )?;

            let relation_sql = if field_type == FieldType::Relation {
                let source_column = sanitize_sql_identifier(&field.normalized_name);

                format!(
                    "EXISTS (
                        SELECT 1
                        FROM {} AS {related_alias}
                        WHERE {related_alias}.id::BIGINT =
                            {table_name}.{source_column}
                        AND {related_filter}
                    )",
                    context.table_name
                )
            } else {
                format!(
                    "EXISTS (
                        SELECT 1
                        FROM relation_multiple_values AS {link_alias}
                        JOIN {} AS {related_alias}
                            ON {related_alias}.id::BIGINT =
                               {link_alias}.related_record_id
                        WHERE {link_alias}.field_uuid = '{}'
                          AND {link_alias}.source_record_id =
                              {table_name}.id::BIGINT
                          AND {related_filter}
                    )",
                    context.table_name, field.uuid
                )
            };

            clauses.push(relation_sql);
            continue;
        }

        let column_name = sanitize_sql_identifier(&field.normalized_name);

        let definition = resolve_field_definition(field_type.as_str())
            .map_err(|err| AppError::Validation(err.to_string()))?;

        let clause = if let Some(operators) = raw_condition.as_object() {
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
                            depth,
                        );
                    }

                    let sql = definition
                        .build_sql_filter(&column_name, operator, expected_value)
                        .map_err(|err| AppError::Validation(err.to_string()))?;

                    Ok(qualify_sql_column(&sql, &column_name, table_name))
                })
                .collect::<Result<Vec<_>, AppError>>()?;

            format!("({})", sub_clauses.join(" AND "))
        } else {
            if field_type == FieldType::RelationMultiple {
                return Err(AppError::Validation(
                    "relation_multiple filters require contains or in".to_string(),
                ));
            }

            let sql = definition
                .build_sql_filter(&column_name, FieldFilterOperator::Eq, raw_condition)
                .map_err(|err| AppError::Validation(err.to_string()))?;

            qualify_sql_column(&sql, &column_name, table_name)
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
    let field_key = field_key.strip_prefix("bind:").unwrap_or(field_key);

    let field_key =
        validate_field_name(field_key).map_err(|error| AppError::Validation(error.to_string()))?;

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
    let object = filter
        .as_object()
        .ok_or_else(|| AppError::Validation("filter must be a JSON object".to_string()))?;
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
    depth: usize,
) -> Result<String, AppError> {
    let field_uuid = field.uuid;
    let link_alias = format!("relation_link_filter_{depth}");

    let condition = match operator {
        FieldFilterOperator::Contains => {
            let id = expected.as_i64().filter(|id| *id > 0).ok_or_else(|| {
                AppError::Validation("contains requires a positive record ID".to_string())
            })?;

            format!("{link_alias}.related_record_id = {id}")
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
                "{link_alias}.related_record_id IN ({})",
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
        "EXISTS (
            SELECT 1
            FROM relation_multiple_values AS {link_alias}
            WHERE {link_alias}.field_uuid = '{field_uuid}'
              AND {link_alias}.source_record_id = {table_name}.id::BIGINT
              AND {condition}
        )"
    ))
}

fn validate_allowed_field_key(value: &str) -> Result<String, AppError> {
    validate_field_name(value).map_err(|err| AppError::Validation(err.to_string()))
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

fn calculate_record_fields(
    fields: &[custom_table_fields::Model],
    values: &mut serde_json::Map<String, Value>,
) -> Result<(), AppError> {
    let mut resolved = HashSet::new();
    let mut resolving = HashSet::new();

    for field in fields {
        let field_type = FieldType::from_str(&field.r#type)
            .map_err(|error| AppError::Validation(error.to_string()))?;
        if field_type == FieldType::Calculation {
            resolve_calculation_field(
                &field.normalized_name,
                fields,
                values,
                &mut resolved,
                &mut resolving,
            )?;
        }
    }

    Ok(())
}

fn resolve_calculation_field(
    field_name: &str,
    fields: &[custom_table_fields::Model],
    values: &mut serde_json::Map<String, Value>,
    resolved: &mut HashSet<String>,
    resolving: &mut HashSet<String>,
) -> Result<(), AppError> {
    if resolved.contains(field_name) {
        return Ok(());
    }
    if !resolving.insert(field_name.to_string()) {
        return Err(AppError::Validation(format!(
            "circular calculation dependency involving field '{}'",
            field_name
        )));
    }

    let field = fields
        .iter()
        .find(|field| field.normalized_name == field_name)
        .ok_or_else(|| {
            AppError::Validation(format!("calculation field '{}' was not found", field_name))
        })?;
    let field_type = FieldType::from_str(&field.r#type)
        .map_err(|error| AppError::Validation(error.to_string()))?;
    field_type
        .validate_props(&field.props)
        .map_err(|error| AppError::Validation(error.to_string()))?;

    let left_name = crate::custom_tables::field_types::calculation::required_field_name(
        &field.props,
        "left_field",
    )
    .map_err(|error| AppError::Validation(error.to_string()))?;
    let right_name = crate::custom_tables::field_types::calculation::required_field_name(
        &field.props,
        "right_field",
    )
    .map_err(|error| AppError::Validation(error.to_string()))?;

    for operand_name in [left_name, right_name] {
        let operand = fields
            .iter()
            .find(|candidate| candidate.normalized_name == operand_name)
            .ok_or_else(|| {
                AppError::Validation(format!(
                    "calculation field '{}' references unknown field '{}'",
                    field_name, operand_name
                ))
            })?;
        let operand_type = FieldType::from_str(&operand.r#type)
            .map_err(|error| AppError::Validation(error.to_string()))?;
        match operand_type {
            FieldType::Number | FieldType::Decimal | FieldType::Id => {}
            FieldType::Calculation => {
                resolve_calculation_field(operand_name, fields, values, resolved, resolving)?
            }
            _ => {
                return Err(AppError::Validation(format!(
                    "calculation operand '{}' must be a number, decimal, id, or calculation field",
                    operand_name
                )))
            }
        }
    }

    let right_max = fields
        .iter()
        .find(|candidate| candidate.normalized_name == right_name)
        .and_then(|operand| operand.props.get("max"))
        .and_then(Value::as_f64);
    let result = crate::custom_tables::field_types::calculation::calculate_value(
        &field.props,
        values.get(left_name),
        values.get(right_name),
        right_max,
    )
    .map_err(|error| AppError::Validation(error.to_string()))?;
    values.insert(field.normalized_name.clone(), result);
    resolving.remove(field_name);
    resolved.insert(field_name.to_string());

    Ok(())
}

fn parse_sql_value_for_field(
    field: &custom_table_fields::Model,
    raw: &str,
) -> Result<Value, AppError> {
    let field_type = FieldType::from_str(&field.r#type).unwrap_or(FieldType::Text);

    Ok(match field_type {
        FieldType::Boolean => raw
            .parse::<bool>()
            .map(serde_json::Value::Bool)
            .unwrap_or(serde_json::Value::Null),
        FieldType::Number | FieldType::Decimal | FieldType::Calculation => raw
            .parse::<f64>()
            .map(|value| {
                let number =
                    if value.fract() == 0.0 && value >= i64::MIN as f64 && value <= i64::MAX as f64
                    {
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
        FieldType::CreatedAt | FieldType::UpdatedAt => {
            let timestamp = chrono::DateTime::parse_from_rfc3339(raw)
                .or_else(|_| chrono::DateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S%.f%#z"));
            timestamp
                .map(|value| {
                    Value::String(value.to_rfc3339_opts(chrono::SecondsFormat::Micros, true))
                })
                .map_err(|error| {
                    AppError::Validation(format!(
                        "database returned an invalid timestamp value: {error}"
                    ))
                })?
        }
        FieldType::Date
        | FieldType::DateTime
        | FieldType::Text
        | FieldType::Select
        | FieldType::Uuid
        | FieldType::Role => Value::String(raw.to_string()),
        FieldType::Relation => raw
            .parse::<i64>()
            .map(serde_json::Number::from)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        FieldType::MultiSelect | FieldType::Json | FieldType::RelationMultiple => {
            serde_json::from_str(raw).unwrap_or(Value::Null)
        }
    })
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
        let json = serde_json::to_string(value).map_err(|err| {
            AppError::Validation(format!("could not serialize JSON field: {err}"))
        })?;
        return Ok(format!("'{}'::JSONB", escape_sql_string(&json)));
    }

    sql_literal_for_value(value)
}

fn validate_record_against_fields(
    payload: &serde_json::Value,
    fields: &[custom_table_fields::Model],
    require_all_fields: bool,
) -> Result<(), AppError> {
    let obj = payload
        .as_object()
        .ok_or_else(|| AppError::Validation("record payload must be a JSON object".to_string()))?;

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
        } else if field.is_required
            && require_all_fields
            && !matches!(field_type, FieldType::CreatedAt | FieldType::UpdatedAt)
        {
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
            .transpose()?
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

fn qualify_sql_column(sql: &str, column_name: &str, table_name: &str) -> String {
    let mut result = String::with_capacity(sql.len() + table_name.len());
    let mut chars = sql.chars().peekable();
    let mut inside_string = false;

    while let Some(ch) = chars.next() {
        if ch == '\'' {
            result.push(ch);

            // Gérer les apostrophes échappées SQL ('')
            if inside_string && chars.peek() == Some(&'\'') {
                result.push(chars.next().unwrap());
                continue;
            }

            inside_string = !inside_string;
            continue;
        }

        if !inside_string
            && (ch.is_ascii_lowercase()
                || ch.is_ascii_uppercase()
                || ch.is_ascii_digit()
                || ch == '_')
        {
            let mut identifier = String::from(ch);

            while let Some(next) = chars.peek() {
                if next.is_ascii_lowercase()
                    || next.is_ascii_uppercase()
                    || next.is_ascii_digit()
                    || *next == '_'
                {
                    identifier.push(chars.next().unwrap());
                } else {
                    break;
                }
            }

            if identifier == column_name {
                result.push_str(table_name);
                result.push('.');
            }

            result.push_str(&identifier);
        } else {
            result.push(ch);
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use serde_json::json;

    fn field(name: &str, field_type: &str, props: Value) -> custom_table_fields::Model {
        custom_table_fields::Model {
            uuid: Uuid::new_v4(),
            table_uuid: Uuid::new_v4(),
            name: name.to_string(),
            normalized_name: name.to_string(),
            r#type: field_type.to_string(),
            is_unique: false,
            is_required: false,
            props,
            created_at: Utc::now().fixed_offset(),
            updated_at: Utc::now().fixed_offset(),
        }
    }

    #[test]
    fn calculation_fields_resolve_dependencies_before_their_consumers() {
        let fields = vec![
            field(
                "total",
                "calculation",
                json!({
                    "left_field": "subtotal",
                    "right_field": "shipping",
                    "operation": "add"
                }),
            ),
            field(
                "subtotal",
                "calculation",
                json!({
                    "left_field": "price",
                    "right_field": "quantity",
                    "operation": "multiply"
                }),
            ),
            field("price", "number", json!({})),
            field("quantity", "number", json!({})),
            field("shipping", "number", json!({})),
        ];
        let mut values = json!({
            "price": 10,
            "shipping": 3
        })
        .as_object()
        .cloned()
        .unwrap();

        calculate_record_fields(&fields, &mut values).unwrap();

        assert_eq!(values.get("subtotal"), Some(&json!(0.0)));
        assert_eq!(values.get("total"), Some(&json!(3.0)));
    }

    #[test]
    fn calculation_fields_reject_circular_dependencies() {
        let fields = vec![
            field(
                "first",
                "calculation",
                json!({
                    "left_field": "second",
                    "right_field": "amount",
                    "operation": "add"
                }),
            ),
            field(
                "second",
                "calculation",
                json!({
                    "left_field": "first",
                    "right_field": "amount",
                    "operation": "add"
                }),
            ),
            field("amount", "number", json!({})),
        ];
        let mut values = json!({"amount": 1}).as_object().cloned().unwrap();

        assert!(calculate_record_fields(&fields, &mut values).is_err());
    }
}
