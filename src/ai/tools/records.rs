//! AI tools for reading and managing custom table records.
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    context::RequestContext,
    error::AppError,
};
use crate::ai::registry::AiToolDefinition;
use super::can_read_table;

#[derive(Clone, Copy)]
enum Operation { Read, Create, Update, Delete }

fn role_filter(context: &RequestContext, table_uuid: Uuid, operation: Operation) -> Result<Option<Value>, AppError> {
    let table_role = if let Some(portal_table_uuid) = context.portal_table_uuid {
        if portal_table_uuid != table_uuid { return Err(AppError::RecordRestricted); }
        let role = context.user_role.as_ref().ok_or(AppError::RecordRestricted)?;
        Some(role.table_roles.as_ref()
            .and_then(|roles| roles.iter().find(|entry| entry.table_uuid == table_uuid))
            .ok_or(AppError::RecordRestricted)?)
    } else {
        context.user_role.as_ref()
            .and_then(|role| role.table_roles.as_ref())
            .map(|roles| roles.iter().find(|entry| entry.table_uuid == table_uuid).ok_or(AppError::RecordRestricted))
            .transpose()?
    };

    // A non-portal context without an assigned role is administrative.
    let Some(table_role) = table_role else { return Ok(None); };
    let allowed = match operation {
        Operation::Read => table_role.record_permissions.read,
        Operation::Create => table_role.record_permissions.create,
        Operation::Update => table_role.record_permissions.update,
        Operation::Delete => table_role.record_permissions.delete,
    };
    if !allowed { return Err(AppError::RecordRestricted); }
    Ok(table_role.record_filters.clone())
}

fn table_uuid(arguments: &Value) -> Result<Uuid, AppError> {
    arguments.get("table_uuid").and_then(Value::as_str)
        .ok_or_else(|| AppError::Validation("table_uuid is required".into()))?
        .parse::<Uuid>()
        .map_err(|_| AppError::Validation("table_uuid must be a valid UUID".into()))
}

fn record_id(arguments: &Value) -> Result<String, AppError> {
    let id = arguments.get("record_id").and_then(Value::as_str)
        .ok_or_else(|| AppError::Validation("record_id is required and must be a string".into()))?;
    if id.is_empty() || !id.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(AppError::Validation("record_id must be a positive numeric ID".into()));
    }
    Ok(id.to_string())
}

pub(super) fn definitions() -> Vec<AiToolDefinition> {
    vec![
        AiToolDefinition {
            name: "list_records".into(),
            description: "Lists and searches records in a custom table. MANDATORY BEFORE EVERY list_records CALL WITH filters: call list_fields for this exact table_uuid and build every filter key ONLY from the returned fields[].normalized_name values (including every nested relation field key). Never use fields[].name, labels, display names, approximate spellings, inferred names, or names remembered from another table. Verify each filter key against the returned normalized_name list before calling list_records; if a requested field cannot be matched exactly, do not send the filter and explain that the field was not found. For relation filters, use the normalized_name of the relation field at each level, then the normalized_name of fields returned for the related table. Never guess a field path. The filters argument accepts the native Tabler advanced-filter JSON expression: combine conditions with $and / $or arrays and $not, use nested objects to filter through relation fields, and use field operators such as eq, ne, gt, gte, lt, lte, contains, starts_with, ends_with, and in. A field condition can be a direct value (equality) or an object of operators. Dynamic filter keys using the supported bind: and insert: prefixes are also resolved by the filter engine. Preserve this JSON structure when calling the tool. Omit filters to retrieve records without an additional filter. Pagination defaults to 25 records and is capped at 100.".into(),
            parameters: json!({"type":"object","properties":{
                "table_uuid":{"type":"string","description":"UUID of the custom table"},
                "filters":{"type":"object","description":"Optional native Tabler filter expression. Examples: {\"status\":\"paid\"} for equality; {\"$and\":[{\"amount\":{\"gte\":100}},{\"customer\":{\"name\":{\"contains\":\"Martin\"}}}]} for combined and nested relation conditions; {\"$or\":[{\"status\":\"paid\"},{\"status\":\"pending\"}]} for alternatives; {\"$not\":{\"archived\":true}} for negation. Supported field operators: eq, ne, gt, gte, lt, lte, contains, starts_with, ends_with, in (prefixing an operator with $ is also accepted). Relation fields accept nested field conditions; relation_multiple supports contains and in. The $filters wrapper is accepted. Dynamic keys with bind: and insert: are supported; keep their native syntax. Use only exact normalized_name values returned by list_fields for this table (and for each related table). Calling list_fields and checking every filter key is mandatory before constructing filters; never approximate or infer a field name."},
                "offset":{"type":"integer","minimum":0},
                "limit":{"type":"integer","minimum":1,"maximum":100}
            },"required":["table_uuid"]}),
        },
        AiToolDefinition {
            name: "get_record".into(),
            description: "Gets one record by its numeric ID from a custom table.".into(),
            parameters: json!({"type":"object","properties":{
                "table_uuid":{"type":"string"},
                "record_id":{"type":"string","description":"Numeric record ID"}
            },"required":["table_uuid","record_id"]}),
        },
        AiToolDefinition {
            name: "create_record".into(),
            description: "Creates a record in a custom table. Provide field values as a JSON object using normalized field names.".into(),
            parameters: json!({"type":"object","properties":{
                "table_uuid":{"type":"string"},
                "values":{"type":"object","description":"Record field values"}
            },"required":["table_uuid","values"]}),
        },
        AiToolDefinition {
            name: "update_record".into(),
            description: "Updates fields of an existing record. Only supplied fields are changed; use normalized field names.".into(),
            parameters: json!({"type":"object","properties":{
                "table_uuid":{"type":"string"},
                "record_id":{"type":"string"},
                "values":{"type":"object","description":"Fields to update"}
            },"required":["table_uuid","record_id","values"]}),
        },
        AiToolDefinition {
            name: "delete_record".into(),
            description: "Permanently deletes one record from a custom table.".into(),
            parameters: json!({"type":"object","properties":{
                "table_uuid":{"type":"string"},
                "record_id":{"type":"string"}
            },"required":["table_uuid","record_id"]}),
        },
    ]
}

pub(super) async fn execute(
    db: &sea_orm::DatabaseConnection,
    context: &RequestContext,
    name: &str,
    arguments: &Value,
) -> Result<Value, AppError> {
    let table_uuid = table_uuid(arguments)?;
    let service = crate::custom_tables::records::CustomTableRecordService::new(
        crate::custom_tables::repository::SeaOrmCustomTableRepository::new(db.clone()),
        crate::database::query_statistics::QueryStatisticsService::new(db.clone()),
    );

    match name {
        "list_records" => {
            if !can_read_table(context, table_uuid) {
                return Err(AppError::RecordRestricted);
            }
            let filter = role_filter(context, table_uuid, Operation::Read)?;
            let filters = arguments.get("filters").cloned();
            let offset = arguments.get("offset").and_then(Value::as_u64);
            let limit = Some(arguments.get("limit").and_then(Value::as_u64).unwrap_or(25).min(100));
            let result = service.list_records_by_table_with_filter_and_portal_record(
                table_uuid, filters, filter, offset, limit, context.portal_record.as_ref()
            ).await?;
            Ok(json!({"table_uuid": table_uuid, "records": result.records, "total": result.total}))
        }
        "get_record" => {
            if !can_read_table(context, table_uuid) {
                return Err(AppError::RecordRestricted);
            }
            let filter = role_filter(context, table_uuid, Operation::Read)?;
            let record = service.get_record_with_filter(table_uuid, record_id(arguments)?, filter).await?;
            Ok(json!({"table_uuid": table_uuid, "record": record}))
        }
        "create_record" => {
            let filter = role_filter(context, table_uuid, Operation::Create)?;
            let values = arguments.get("values").cloned()
                .ok_or_else(|| AppError::Validation("values is required".into()))?;
            let record = service.create_record_with_filter(table_uuid, values, filter).await?;
            Ok(json!({"table_uuid": table_uuid, "record": record}))
        }
        "update_record" => {
            let filter = role_filter(context, table_uuid, Operation::Update)?;
            let values = arguments.get("values").cloned()
                .ok_or_else(|| AppError::Validation("values is required".into()))?;
            let record = service.update_record_with_filter(table_uuid, record_id(arguments)?, values, filter).await?;
            Ok(json!({"record": record}))
        }
        "delete_record" => {
            let filter = role_filter(context, table_uuid, Operation::Delete)?;
            service.delete_record_with_filter(table_uuid, record_id(arguments)?, filter).await?;
            Ok(json!({"success": true, "table_uuid": table_uuid}))
        }
        _ => Err(AppError::Validation(format!("Unknown record tool: {name}"))),
    }
}
