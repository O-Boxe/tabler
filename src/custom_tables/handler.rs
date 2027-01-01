use axum::{
    body::Body,
    http::{header, HeaderValue, Response},
    Json, extract::{Extension, Multipart, Path, Query, State},
};
use uuid::Uuid;

use crate::{
    custom_tables::{
        duplicate::{DuplicateCustomTableRequest, DuplicateCustomTableResponse},
        dto::{
            CreateCustomFieldRequest, CreateCustomTableRequest, CreateCustomTableViewRequest,
            UpdateCustomTableRelationMetadataRequest, UpdateCustomTableRequest,
            UpdateCustomTableViewRequest,
        },
        field_type::FieldType,
        projection::RecordProjectionService,
        repository::SeaOrmCustomTableRepository,
        records::{CustomTableRecordResponse, CustomTableRecordService, CustomTableRecordsResponse},
    },
    context::RequestContext,
    error::AppError,
    state::AppState,
};

pub async fn get_custom_table_write_statistics(
    State(state): State<AppState>,
    Extension(_context): Extension<RequestContext>,
    Path(table_uuid): Path<Uuid>,
) -> Result<Json<Vec<crate::database::write_statistics::WriteFieldStatisticsResponse>>, AppError> {
    state.custom_table_service.get_table(table_uuid).await?;
    let statistics = state.write_statistics_service.list_by_table(table_uuid).await?;
    Ok(Json(statistics))
}

pub async fn get_custom_table_filter_statistics(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(table_uuid): Path<Uuid>,
) -> Result<Json<Vec<crate::database::query_statistics::QueryFieldStatisticsResponse>>, AppError> {
    // Vérifie que la table existe avant de retourner ses statistiques.
    state.custom_table_service.get_table(table_uuid).await?;

    let statistics = state
        .query_statistics_service
        .list_by_table(table_uuid)
        .await?;

    Ok(Json(statistics))
}

pub async fn get_custom_tables(
    State(state): State<AppState>,
    Query(query): Query<CustomTableQuery>,
) -> Result<Json<Vec<crate::custom_tables::dto::CustomTableResponse>>, AppError> {
    if query.include.as_deref() == Some("fields") {
        let tables = state.custom_table_service.list_tables_with_fields().await?;
        Ok(Json(tables))
    } else {
        let tables = state.custom_table_service.list_tables().await?;
        Ok(Json(tables))
    }
    
}

// pub async fn get_custom_table(
//     State(state): State<AppState>,
//     Path(uuid): Path<Uuid>,
// ) -> Result<Json<crate::custom_tables::dto::CustomTableResponse>, AppError> {
//     let table = state.custom_table_service.get_table(uuid).await?;
//     Ok(Json(table))
// }
// pub async fn get_custom_table_with_fields(
//     State(state): State<AppState>,
//     Path(uuid): Path<Uuid>,
// ) -> Result<Json<crate::custom_tables::dto::CustomTableWithFieldsResponse>, AppError> {
//     let table = state.custom_table_service.get_table_with_fields(uuid).await?;
//     Ok(Json(table))
// }
pub async fn get_custom_table(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
    Query(query): Query<CustomTableQuery>,
) -> Result<Json<crate::custom_tables::dto::CustomTableResponse>, AppError> {
    if query.include.as_deref() == Some("fields") {
        let table = state.custom_table_service.get_table_with_fields(uuid).await?;
        Ok(Json(table))
    } else {
        let table = state.custom_table_service.get_table(uuid).await?;
        Ok(Json(table))
    }
}

pub async fn duplicate_custom_table(
    State(state): State<AppState>,
    Json(payload): Json<DuplicateCustomTableRequest>,
) -> Result<Json<DuplicateCustomTableResponse>, AppError> {
    let result = state.custom_table_duplicate_service.duplicate(payload).await?;
    Ok(Json(result))
}

pub async fn create_custom_table(
    State(state): State<AppState>,
    Json(payload): Json<CreateCustomTableRequest>,
) -> Result<Json<crate::custom_tables::dto::CustomTableResponse>, AppError> {
    let table = state.custom_table_service.create_table(payload).await?;
    Ok(Json(table))
}

pub async fn update_custom_table(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
    Json(payload): Json<UpdateCustomTableRequest>,
) -> Result<Json<crate::custom_tables::dto::CustomTableResponse>, AppError> {
    let table = state.custom_table_service.update_table(uuid, payload).await?;
    Ok(Json(table))
}

pub async fn update_custom_table_relation_metadata(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
    Json(payload): Json<UpdateCustomTableRelationMetadataRequest>,
) -> Result<Json<crate::custom_tables::dto::CustomTableResponse>, AppError> {
    let table = state
        .custom_table_service
        .update_relation_metadata(uuid, payload)
        .await?;
    Ok(Json(table))
}

pub async fn get_custom_table_views(
    State(state): State<AppState>,
    Path(table_uuid): Path<Uuid>,
) -> Result<Json<Vec<crate::custom_tables::dto::CustomTableViewResponse>>, AppError> {
    let views = state.custom_table_view_service.list_views(table_uuid).await?;
    Ok(Json(views))
}

pub async fn create_custom_table_view(
    State(state): State<AppState>,
    Path(table_uuid): Path<Uuid>,
    Json(payload): Json<CreateCustomTableViewRequest>,
) -> Result<Json<crate::custom_tables::dto::CustomTableViewResponse>, AppError> {
    let view = state
        .custom_table_view_service
        .create_view(table_uuid, payload)
        .await?;
    Ok(Json(view))
}

pub async fn get_custom_table_view(
    State(state): State<AppState>,
    Path((table_uuid, view_uuid)): Path<(Uuid, Uuid)>,
) -> Result<Json<crate::custom_tables::dto::CustomTableViewResponse>, AppError> {
    let view = state
        .custom_table_view_service
        .get_view(table_uuid, view_uuid)
        .await?;
    Ok(Json(view))
}

pub async fn update_custom_table_view(
    State(state): State<AppState>,
    Path((table_uuid, view_uuid)): Path<(Uuid, Uuid)>,
    Json(payload): Json<UpdateCustomTableViewRequest>,
) -> Result<Json<crate::custom_tables::dto::CustomTableViewResponse>, AppError> {
    let view = state
        .custom_table_view_service
        .update_view(table_uuid, view_uuid, payload)
        .await?;
    Ok(Json(view))
}

pub async fn delete_custom_table_view(
    State(state): State<AppState>,
    Path((table_uuid, view_uuid)): Path<(Uuid, Uuid)>,
) -> Result<(), AppError> {
    state
        .custom_table_view_service
        .delete_view(table_uuid, view_uuid)
        .await
}

pub async fn delete_custom_table(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
) -> Result<(), AppError> {
    state.custom_table_service.delete_table(uuid).await?;
    Ok(())
}

pub async fn get_custom_table_fields(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
) -> Result<Json<Vec<crate::custom_tables::dto::CustomFieldResponse>>, AppError> {
    let fields = state.custom_table_service.list_fields_by_table_uuid(uuid).await?;
    Ok(Json(fields))
}

pub async fn create_custom_field(
    State(state): State<AppState>,
    Path(uuid): Path<Uuid>,
    Json(payload): Json<CreateCustomFieldRequest>,
) -> Result<Json<crate::custom_tables::dto::CustomFieldResponse>, AppError> {
    let field = state.custom_table_service.create_field(uuid, payload).await?;
    Ok(Json(field))
}

pub async fn update_custom_field(
    State(state): State<AppState>,
    Path(field_uuid): Path<Uuid>,
    Json(payload): Json<UpdateCustomFieldRequest>,
) -> Result<Json<crate::custom_tables::dto::CustomFieldResponse>, AppError> {
    let field = state
        .custom_table_service
        .update_field(
            field_uuid,
            payload.name,
            payload.field_type,
            payload.is_unique,
            payload.is_required,
            payload.props,
        )
        .await?;

    Ok(Json(field))
}

pub async fn delete_custom_field(
    State(state): State<AppState>,
    Path(field_uuid): Path<Uuid>,
) -> Result<(), AppError> {
    state.custom_table_service.delete_field(field_uuid).await?;
    Ok(())
}

fn record_role_scope(
    context: &RequestContext,
    table_uuid: Uuid,
    operation: RecordOperation,
) -> Result<Option<serde_json::Value>, AppError> {
    // Les utilisateurs hors portail (admins) ne sont pas soumis aux rôles portail.
    if context.portal_table_uuid.is_none() {
        return Ok(None);
    }

    let role = context.user_role.as_ref().ok_or(AppError::RecordRestricted)?;

    // if context.portal_table_uuid != Some(table_uuid) || role.table_uuid != Some(table_uuid) {
    //     return Err(AppError::AccessRestricted);
    // }

    let table_role = role
        .table_roles
        .as_ref()
        .and_then(|roles| roles.iter().find(|entry| entry.table_uuid == table_uuid))
        .ok_or(AppError::RecordRestricted)?;

    let allowed = match operation {
        RecordOperation::Read => table_role.record_permissions.read,
        RecordOperation::Create => table_role.record_permissions.create,
        RecordOperation::Update => table_role.record_permissions.update,
        RecordOperation::Delete => table_role.record_permissions.delete,
    };

    if !allowed {
        return Err(AppError::RecordRestricted);
    }

    Ok(table_role.record_filters.clone())
}

#[derive(Clone, Copy)]
enum RecordOperation {
    Read,
    Create,
    Update,
    Delete,
}

#[derive(Clone, Copy)]
enum TableOperation {
    ClearRecords,
    ClearColumn,
}

fn ensure_table_operation(
    context: &RequestContext,
    table_uuid: Uuid,
    operation: TableOperation,
) -> Result<(), AppError> {
    // Les utilisateurs hors portail (admins) ne sont pas soumis aux rôles portail.
    if context.portal_table_uuid.is_none() {
        return Ok(());
    }

    let role = context.user_role.as_ref().ok_or(AppError::RecordRestricted)?;

    if context.portal_table_uuid != Some(table_uuid) || role.table_uuid != Some(table_uuid) {
        return Err(AppError::RecordRestricted);
    }

    let table_role = role
        .table_roles
        .as_ref()
        .and_then(|roles| roles.iter().find(|entry| entry.table_uuid == table_uuid))
        .ok_or(AppError::RecordRestricted)?;

    let allowed = match operation {
        TableOperation::ClearRecords => table_role.table_permissions.clear_records,
        TableOperation::ClearColumn => table_role.table_permissions.clear_column,
    };

    if !allowed {
        return Err(AppError::RecordRestricted);
    }

    Ok(())
}

pub async fn export_custom_table_csv(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(table_uuid): Path<Uuid>,
    Query(query): Query<CustomTableRecordsQuery>,
) -> Result<Response<Body>, AppError> {
    let role_filter = record_role_scope(&context, table_uuid, RecordOperation::Read)?;
    let filters = parse_record_filters(query.filters)?;

    let (filename, csv) = state
        .export_service
        .export_csv(table_uuid, filters, role_filter)
        .await?;

    let disposition = format!("attachment; filename=\"{}\"", filename);
    Response::builder()
        .status(axum::http::StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            HeaderValue::from_str(&disposition)
                .map_err(|error| AppError::Validation(format!("invalid export filename: {error}")))?,
        )
        .body(Body::from(csv))
        .map_err(|error| AppError::Validation(format!("could not build CSV response: {error}")))
}
pub async fn get_custom_table_records(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(uuid): Path<Uuid>,
    Query(query): Query<CustomTableRecordsQuery>,
) -> Result<Json<CustomTableRecordsResponse>, AppError> {
    let role_filter = record_role_scope(&context, uuid, RecordOperation::Read)?;
    let filters = parse_record_filters(query.filters)?;
    let records = state
        .custom_table_record_service
        .list_records_by_table_with_filter_and_portal_record(
            uuid,
            filters,
            role_filter,
            query.offset,
            query.limit,
            context.portal_record.as_ref(),
        )
        .await?;
    Ok(Json(records))
}

pub async fn clear_custom_table_records(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(uuid): Path<Uuid>,
) -> Result<(), AppError> {
    ensure_table_operation(&context, uuid, TableOperation::ClearRecords)?;
    state.custom_table_record_service.clear_records(uuid).await
}

pub async fn clear_custom_field_values(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path((table_uuid, field_uuid)): Path<(Uuid, Uuid)>,
) -> Result<(), AppError> {
    ensure_table_operation(&context, table_uuid, TableOperation::ClearColumn)?;
    state
        .custom_table_record_service
        .clear_field_values(table_uuid, field_uuid)
        .await
}

#[derive(serde::Deserialize, Default)]
pub struct CustomTableRecordsQuery {
    #[serde(default, rename = "$filters")]
    pub filters: Option<String>,
    pub offset: Option<u64>,
    pub limit: Option<u64>,
}

fn parse_record_filters(
    filters: Option<String>,
) -> Result<Option<serde_json::Value>, AppError> {
    filters
        .map(|filters| {
            serde_json::from_str(&filters).map_err(|error| {
                AppError::Validation(format!("$filters must contain valid JSON: {error}"))
            })
        })
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn custom_table_record_filters_parse_json_objects() {
        let filters = parse_record_filters(Some(
            r#"{"$or":[{"mon_uuid":{"eq":"mon"}},{"mon_texte":{"contains":"mon"}}]}"#
                .to_string(),
        ))
        .unwrap();

        assert_eq!(
            filters,
            Some(json!({
                "$or": [
                    { "mon_uuid": { "eq": "mon" } },
                    { "mon_texte": { "contains": "mon" } }
                ]
            }))
        );
    }
}

#[derive(serde::Deserialize, Default)]
pub struct CustomTableQuery {
    pub include: Option<String>,
}


#[derive(serde::Deserialize)]
pub struct RecordProjectionRequest {
    pub configuration: serde_json::Value,
}

pub async fn project_custom_table_record(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path((table_uuid, record_id)): Path<(Uuid, String)>,
    Json(payload): Json<RecordProjectionRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let role_filter = record_role_scope(&context, table_uuid, RecordOperation::Read)?;

    let repository = SeaOrmCustomTableRepository::new(state.db.clone());
    let records = CustomTableRecordService::new(
        repository.clone(),
        state.query_statistics_service.clone(),
    );
    let projection_service = RecordProjectionService::new(
        repository,
        records,
        state.constant_service.clone(),
    );

    let projected = projection_service
        .project(table_uuid, record_id, payload.configuration, role_filter)
        .await?;

    Ok(Json(projected))
}

pub async fn get_custom_table_record(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path((table_uuid, record_id)): Path<(Uuid, String)>,
) -> Result<Json<CustomTableRecordResponse>, AppError> {
    let role_filter = record_role_scope(&context, table_uuid, RecordOperation::Read)?;
    let record = state
        .custom_table_record_service
        .get_record_with_filter(table_uuid, record_id, role_filter)
        .await?;
    Ok(Json(record))
}

async fn validate_file_field_ownership(
    state: &AppState,
    context: &RequestContext,
    table_uuid: Uuid,
    payload: &serde_json::Value,
) -> Result<(), AppError> {
    let fields = state.custom_table_service.list_fields_by_table_uuid(table_uuid).await?;
    for field in fields.iter().filter(|field| field.field_type == "file") {
        let Some(value) = payload.get(&field.normalized_name).or_else(|| payload.get(&field.name)) else {
            continue;
        };
        if value.is_null() {
            continue;
        }
        if context.portal_context.is_some() || context.user_session.is_none() {
            return Err(AppError::AccessRestricted);
        }
        let raw = value.as_str().ok_or_else(|| {
            AppError::Validation(format!("file field '{}' must contain a file UUID", field.name))
        })?;
        let uuid = Uuid::parse_str(raw).map_err(|_| {
            AppError::Validation(format!("file field '{}' contains an invalid UUID", field.name))
        })?;
        state.file_service.get(uuid, context).await?;
    }
    Ok(())
}

pub async fn create_custom_table_record(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(uuid): Path<Uuid>,
    Json(payload): Json<serde_json::Value>,
) -> Result<Json<CustomTableRecordResponse>, AppError> {
    let role_filter = record_role_scope(&context, uuid, RecordOperation::Create)?;
    validate_file_field_ownership(&state, &context, uuid, &payload).await?;
    let record = state
        .custom_table_record_service
        .create_record_with_filter(uuid, payload, role_filter)
        .await?;
    Ok(Json(record))
}

pub async fn update_custom_table_record(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path((table_uuid, record_id)): Path<(Uuid, String)>,
    Json(payload): Json<serde_json::Value>,
) -> Result<Json<CustomTableRecordResponse>, AppError> {
    let role_filter = record_role_scope(&context, table_uuid, RecordOperation::Update)?;
    validate_file_field_ownership(&state, &context, table_uuid, &payload).await?;
    let record = state
        .custom_table_record_service
        .update_record_with_filter(table_uuid, record_id, payload, role_filter)
        .await?;
    Ok(Json(record))
}

pub async fn delete_custom_table_record(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path((table_uuid, record_id)): Path<(Uuid, String)>,
) -> Result<(), AppError> {
    let role_filter = record_role_scope(&context, table_uuid, RecordOperation::Delete)?;
    state
        .custom_table_record_service
        .delete_record_with_filter(table_uuid, record_id, role_filter)
        .await?;
    Ok(())
}

#[derive(serde::Deserialize)]
pub struct UpdateCustomFieldRequest {
    pub name: Option<String>,
    pub field_type: Option<FieldType>,
    pub is_unique: Option<bool>,
    pub is_required: Option<bool>,
    pub props: Option<serde_json::Value>,
}

 

async fn parse_import_multipart(
    mut multipart: Multipart,
) -> Result<crate::custom_tables::import::ImportRequest, AppError> {
    let mut csv_content = None;
    let mut bindings = None;
    let mut delimiter = None;
    let mut match_field = None;

    while let Some(field) = multipart.next_field().await
        .map_err(|error| AppError::Validation(format!("invalid multipart upload: {}", error)))?
    {
        let name = field.name().unwrap_or_default().to_string();
        match name.as_str() {
            "file" | "csv" => {
                let bytes = field.bytes().await
                    .map_err(|error| AppError::Validation(format!("could not read CSV file: {}", error)))?;
                csv_content = Some(String::from_utf8(bytes.to_vec())
                    .map_err(|_| AppError::Validation("CSV file must be UTF-8 encoded".to_string()))?);
            }
            "bindings" => {
                let raw = field.text().await
                    .map_err(|error| AppError::Validation(format!("could not read bindings: {}", error)))?;
                bindings = Some(serde_json::from_str(&raw)
                    .map_err(|error| AppError::Validation(format!("invalid bindings JSON: {}", error)))?);
            }
            "delimiter" => {
                let raw = field.text().await
                    .map_err(|error| AppError::Validation(format!("could not read delimiter: {}", error)))?;
                let mut chars = raw.chars();
                delimiter = chars.next();
                if chars.next().is_some() {
                    return Err(AppError::Validation("delimiter must be a single character".to_string()));
                }
            }
            "match_field" => {
                let raw = field.text().await
                    .map_err(|error| AppError::Validation(format!("could not read match field: {}", error)))?;
                if !raw.trim().is_empty() {
                    match_field = Some(Uuid::parse_str(raw.trim())
                        .map_err(|error| AppError::Validation(format!("invalid match field UUID: {}", error)))?);
                }
            }
            _ => {}
        }
    }

    Ok(crate::custom_tables::import::ImportRequest {
        csv_content: csv_content.ok_or_else(|| AppError::Validation("multipart field 'file' is required".to_string()))?,
        bindings: bindings.ok_or_else(|| AppError::Validation("multipart field 'bindings' is required".to_string()))?,
        delimiter,
        match_field,
    })
}

async fn validate_import_file_ownership(
    state: &AppState,
    context: &RequestContext,
    table_uuid: Uuid,
    preview: &mut crate::custom_tables::import::ImportPreview,
) -> Result<bool, AppError> {
    let fields = state.custom_table_service.list_fields_by_table_uuid(table_uuid).await?;
    let file_fields = fields
        .iter()
        .filter(|field| field.field_type == "file")
        .collect::<Vec<_>>();
    let mut all_files_accessible = true;

    for row in &mut preview.rows {
        let Some(values) = row.values.as_object() else {
            continue;
        };

        for field in &file_fields {
            let Some(value) = values.get(&field.normalized_name) else {
                continue;
            };
            if value.is_null() {
                continue;
            }

            let accessible = match value.as_str().and_then(|raw| Uuid::parse_str(raw).ok()) {
                Some(file_uuid) => state.file_service.get(file_uuid, context).await.is_ok(),
                None => false,
            };

            if !accessible {
                all_files_accessible = false;
                row.valid = false;
                row.errors.push(crate::custom_tables::import::ImportFieldError {
                    field_uuid: Some(field.uuid),
                    field_name: Some(field.name.clone()),
                    message: "file does not exist or is not accessible by the current user".to_string(),
                });
            }
        }
    }

    preview.valid_rows = preview.rows.iter().filter(|row| row.valid).count();
    preview.invalid_rows = preview.rows.len() - preview.valid_rows;
    Ok(all_files_accessible)
}

pub async fn preview_custom_table_import(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(table_uuid): Path<Uuid>,
    multipart: Multipart,
) -> Result<Json<crate::custom_tables::import::ImportPreview>, AppError> {
    record_role_scope(&context, table_uuid, RecordOperation::Create)?;
    let request = parse_import_multipart(multipart).await?;
    if request.match_field.is_some() {
        record_role_scope(&context, table_uuid, RecordOperation::Update)?;
    }
    let mut preview = state.import_service.preview(table_uuid, &request).await?;
    validate_import_file_ownership(&state, &context, table_uuid, &mut preview).await?;
    Ok(Json(preview))
}

pub async fn execute_custom_table_import(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Path(table_uuid): Path<Uuid>,
    multipart: Multipart,
) -> Result<Json<crate::custom_tables::import::ImportExecutionResult>, AppError> {
    let create_role_filter = record_role_scope(&context, table_uuid, RecordOperation::Create)?;
    let request = parse_import_multipart(multipart).await?;
    let update_role_filter = if request.match_field.is_some() {
        Some(record_role_scope(&context, table_uuid, RecordOperation::Update)?)
    } else {
        None
    };
    let mut preview = state.import_service.preview(table_uuid, &request).await?;
    if !validate_import_file_ownership(&state, &context, table_uuid, &mut preview).await? {
        return Err(AppError::AccessRestricted);
    }
    let result = state.import_service.execute(table_uuid, &request, create_role_filter, update_role_filter.flatten()).await?;
    Ok(Json(result))
}
