use std::{collections::HashMap, str::FromStr};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::{
    custom_tables::{
        dto::{
            CreateCustomFieldRequest, CreateCustomTableRequest,
            CustomTableResponse, UpdateCustomTableRelationMetadataRequest,
        },
        field_type::FieldType,
        records::CustomTableRecordService,
        repository::CustomTableRepository,
        service::CustomTableService,
    },
    error::AppError,
};

#[derive(Debug, Clone, Deserialize)]
pub struct DuplicateCustomTableRequest {
    pub table_uuid: Uuid,
    pub plural_name: String,
    pub singular_name: String,
    pub symbol: String,
    #[serde(default)]
    pub include_records: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DuplicateCustomTableResponse {
    pub table: CustomTableResponse,
    pub records_copied: u64,
}

#[derive(Clone)]
pub struct CustomTableDuplicateService<R> {
    table_service: CustomTableService<R>,
    record_service: CustomTableRecordService<R>,
}

impl<R> CustomTableDuplicateService<R>
where
    R: CustomTableRepository + Clone,
{
    pub fn new(
        table_service: CustomTableService<R>,
        record_service: CustomTableRecordService<R>,
    ) -> Self {
        Self {
            table_service,
            record_service,
        }
    }

    pub async fn duplicate(
        &self,
        payload: DuplicateCustomTableRequest,
    ) -> Result<DuplicateCustomTableResponse, AppError> {
        let transaction = self.table_service.begin_transaction().await?;
        let result = self.duplicate_in_transaction(payload, &transaction).await;
        match result {
            Ok(response) => {
                transaction.commit().await.map_err(AppError::from)?;
                Ok(response)
            }
            Err(error) => {
                transaction.rollback().await.map_err(AppError::from)?;
                Err(error)
            }
        }
    }

    async fn duplicate_in_transaction(
        &self,
        payload: DuplicateCustomTableRequest,
        transaction: &sea_orm::DatabaseTransaction,
    ) -> Result<DuplicateCustomTableResponse, AppError> {
        if payload.plural_name.trim().is_empty()
            || payload.singular_name.trim().is_empty()
        {
            return Err(AppError::Validation(
                "plural_name and singular_name are required".to_string(),
            ));
        }

        let source = self
            .table_service
            .get_table_with_fields(payload.table_uuid)
            .await?;

        let target = self
            .table_service
            .create_table_in_transaction(CreateCustomTableRequest {
                plural_name: payload.plural_name,
                singular_name: payload.singular_name,
                symbol: payload.symbol,
            }, transaction)
            .await?;

        let source_fields = source.custom_fields.clone().unwrap_or_default();
        let mut field_uuid_map = HashMap::new();

        // create_table creates the mandatory id field itself.
        for field in source_fields.iter().filter(|field| {
            field.normalized_name != "id" && field.field_type != FieldType::Id.as_str()
        }) {
            let mut props = field.props.clone();
            rewrite_references(&mut props, source.uuid, target.uuid, &HashMap::new());
            // relation_multiple line-management field UUIDs can only be remapped
            // after every destination field has been created.
            if field.field_type == FieldType::RelationMultiple.as_str() {
                if let Some(object) = props.as_object_mut() {
                    object.remove("line_management");
                }
            }

            let created = self
                .table_service
                .create_field_in_transaction(
                    target.uuid,
                    CreateCustomFieldRequest {
                        name: field.name.clone(),
                        normalized_name: Some(field.normalized_name.clone()),
                        field_type: FieldType::from_str(&field.field_type)
                            .map_err(|error| AppError::Validation(error.to_string()))?,
                        is_unique: Some(field.is_unique),
                        is_required: Some(field.is_required),
                        props: Some(props),
                    },
                    transaction,
                )
                .await?;

            field_uuid_map.insert(field.uuid, created.uuid);
        }

        // Rewrite references between fields after every destination UUID is known.
        for field in source_fields.iter().filter(|field| {
            field.normalized_name != "id" && field.field_type != FieldType::Id.as_str()
        }) {
            let new_uuid = field_uuid_map.get(&field.uuid).ok_or_else(|| {
                AppError::Validation(format!("missing duplicated field mapping for {}", field.uuid))
            })?;
            let mut props = field.props.clone();
            rewrite_references(&mut props, source.uuid, target.uuid, &field_uuid_map);

            self.table_service
                .update_field_props_in_transaction(
                    *new_uuid,
                    props,
                    transaction,
                )
                .await?;
        }

        // Keep relation display/filter metadata, but point it at the new field UUIDs.
        let relation_display_fields = rewrite_metadata(
            source.relation_display_fields.clone(),
            &field_uuid_map,
        );
        let relation_filter_fields = rewrite_metadata(
            source.relation_filter_fields.clone(),
            &field_uuid_map,
        );

        let metadata_payload: UpdateCustomTableRelationMetadataRequest =
            serde_json::from_value(serde_json::json!({
                "relation_display_fields": relation_display_fields,
                "relation_filter_fields": relation_filter_fields,
            }))
            .map_err(|error| AppError::Validation(error.to_string()))?;

        self.table_service
            .update_relation_metadata_in_transaction(target.uuid, metadata_payload, transaction)
            .await?;

        let mut records_copied = 0_u64;
        if payload.include_records {
            const PAGE_SIZE: u64 = 500;
            loop {
                let page = self
                    .record_service
                    .list_records_by_table(
                        source.uuid,
                        None,
                        Some(records_copied),
                        Some(PAGE_SIZE),
                    )
                    .await?;

                if page.records.is_empty() {
                    break;
                }

                for record in page.records {
                    let mut values = record.values;
                    if let Value::Object(ref mut object) = values {
                        object.remove("id");

                        // Text fields must always be represented as JSON strings.
                        // Normalize legacy/non-string scalar values while copying.
                        for field in &source_fields {
                            if field.field_type != FieldType::Text.as_str() {
                                continue;
                            }
                            if let Some(value) = object.get_mut(&field.normalized_name) {
                                if !value.is_null() && !value.is_string() {
                                    *value = Value::String(match value {
                                        Value::Bool(value) => value.to_string(),
                                        Value::Number(value) => value.to_string(),
                                        Value::Array(_) | Value::Object(_) => {
                                            serde_json::to_string(value).map_err(|error| {
                                                AppError::Validation(error.to_string())
                                            })?
                                        }
                                        Value::Null | Value::String(_) => unreachable!(),
                                    });
                                }
                            }
                        }
                    }

                    self.record_service
                        .create_record_in_transaction(target.uuid, values, transaction)
                        .await?;
                    records_copied += 1;
                }

                if records_copied >= page.total as u64 {
                    break;
                }
            }
        }

        let table = self.table_service.get_table_with_fields_in_transaction(target.uuid, transaction).await?;

        Ok(DuplicateCustomTableResponse {
            table,
            records_copied,
        })
    }
}

fn rewrite_references(
    value: &mut Value,
    source_table: Uuid,
    target_table: Uuid,
    fields: &HashMap<Uuid, Uuid>,
) {
    match value {
        Value::String(text) => {
            if text == &source_table.to_string() {
                *text = target_table.to_string();
            } else if let Ok(uuid) = Uuid::parse_str(text) {
                if let Some(replacement) = fields.get(&uuid) {
                    *text = replacement.to_string();
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                rewrite_references(item, source_table, target_table, fields);
            }
        }
        Value::Object(object) => {
            for item in object.values_mut() {
                rewrite_references(item, source_table, target_table, fields);
            }
        }
        _ => {}
    }
}

fn rewrite_metadata(
    metadata: Option<Value>,
    fields: &HashMap<Uuid, Uuid>,
) -> Option<Value> {
    metadata.map(|mut value| {
        rewrite_references(&mut value, Uuid::nil(), Uuid::nil(), fields);
        value
    })
}
