//! AI tools for inspecting custom table fields.
use sea_orm::{ColumnTrait, EntityTrait, QueryOrder, QueryFilter};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{context::RequestContext, entities::custom_table_fields, error::AppError};

use super::can_read_table;

pub(super) fn declarations() -> Vec<Value> {
    vec![json!({
        "name": "list_fields",
        "description": "Lists the fields belonging to a custom table. Use this when the user asks about columns or field definitions.",
        "parameters": {
            "type": "OBJECT",
            "properties": {
                "table_uuid": {
                    "type": "STRING",
                    "description": "UUID of the custom table"
                }
            },
            "required": ["table_uuid"]
        }
    })]
}

pub(super) async fn execute(
    db: &sea_orm::DatabaseConnection,
    context: &RequestContext,
    arguments: &Value,
) -> Result<Value, AppError> {
    let table_uuid = arguments.get("table_uuid")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::Validation("table_uuid is required".into()))?
        .parse::<Uuid>()
        .map_err(|_| AppError::Validation("table_uuid must be a valid UUID".into()))?;

    if !can_read_table(context, table_uuid) {
        return Err(AppError::Validation("You do not have permission to read this table".into()));
    }

    let fields = custom_table_fields::Entity::find()
        .filter(custom_table_fields::Column::TableUuid.eq(table_uuid))
        .order_by_asc(custom_table_fields::Column::created_at)
        .all(db)
        .await?;

    let result = fields.into_iter().map(|field| json!({
        "uuid": field.uuid,
        "name": field.name,
        "normalized_name": field.normalized_name,
        "type": field.r#type,
        "is_unique": field.is_unique,
        "is_required": field.is_required,
        "props": field.props
    })).collect::<Vec<_>>();
    let count = result.len();

    Ok(json!({ "table_uuid": table_uuid, "fields": result, "count": count }))
}
